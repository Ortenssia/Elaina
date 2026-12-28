import { useLayoutEffect } from "react";
import type React from "react";
import type {
  TheaterCharacterCard,
  TheaterChronicleEntry,
  TheaterCompactionSettings,
  TheaterMemoryTable,
  TheaterMemoryTableUpdateMode,
  TheaterPersonaAnalyzerConfig,
  TheaterPersonaDossierGroup,
} from "../../../Service/theaterApi";
import {
  createTheaterStore,
  createTheaterStoreHook,
  makeStoreFieldSetter,
} from "./createTheaterStore";

export interface TheaterBranchChronicleStats {
  onBranch: TheaterChronicleEntry[];
  hiddenCount: number;
  hiddenNodeIds: Set<string>;
  unarchivedCount: number;
  eligibleCount: number;
  nextBatchCount: number;
  activeSmallCount: number;
  archiveRecommended: boolean;
}

const DEFAULT_COMPACTION_DRAFT: TheaterCompactionSettings = {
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
};

const EMPTY_BRANCH_CHRONICLE_STATS: TheaterBranchChronicleStats = {
  onBranch: [],
  hiddenCount: 0,
  hiddenNodeIds: new Set<string>(),
  unarchivedCount: 0,
  eligibleCount: 0,
  nextBatchCount: 0,
  activeSmallCount: 0,
  archiveRecommended: false,
};

export interface TheaterMemoryState {
  // Owned Notes/Chronicles/MemoryTable/Consciousness drafts & busy states
  consciousnessSavingLocal: boolean;
  savingMemoryTables: boolean;
  refreshingMemoryTables: boolean;
  noteAuthorDraft: string;
  noteDepthDraft: number;
  noteRoleDraft: "system" | "user" | "assistant";
  noteSummaryDraft: string;
  compactionDraft: TheaterCompactionSettings;
  archivingBatch: boolean;
  consolidatingChronicles: boolean;
  editingChronicleId: string | null;
  editingChronicleTitle: string;
  editingChronicleContent: string;
  savingNotes: boolean;
  summarizingSession: boolean;
  // Synced persona/analyzer & derived branch chronicle stats for Notes/Consciousness drawers
  notePersonaDraft: string;
  noteUserNameOverrideDraft: string;
  personaAnalyzerRunning: boolean;
  personaAnalyzerCancelling: boolean;
  personaAnalyzerSaving: boolean;
  branchChronicleStats: TheaterBranchChronicleStats;
  availableGuestCards: TheaterCharacterCard[];
  guestCardIds: string[] | undefined;
  speakerVoiceMap: Record<string, string> | undefined;
}

export interface TheaterMemoryHandlers {
  setNotePersonaDraft: React.Dispatch<React.SetStateAction<string>>;
  setNoteUserNameOverrideDraft: React.Dispatch<React.SetStateAction<string>>;
  onUpdateMemoryTables: (opts: {
    tables?: TheaterMemoryTable[];
    enabled?: boolean;
    autoExtract?: boolean;
    updateMode?: TheaterMemoryTableUpdateMode;
    initDefault?: boolean;
    upgradeTemplate?: boolean;
  }) => Promise<void>;
  onRefreshMemoryTables: () => Promise<void>;
  onArchiveBatch: () => Promise<void>;
  onConsolidateChronicles: () => Promise<void>;
  onToggleChronicleHide: (entry: TheaterChronicleEntry) => Promise<void>;
  onSaveChronicleEdit: () => Promise<void>;
  onPromoteChronicle: (entry: TheaterChronicleEntry) => Promise<void>;
  onDeleteChronicle: (entry: TheaterChronicleEntry) => Promise<void>;
  onSummarizeCurrentSession: () => Promise<void>;
  onSaveStoryNotes: () => Promise<void>;
  onUpdatePersonaAnalyzer: (payload: {
    enabled?: boolean;
    config?: TheaterPersonaAnalyzerConfig;
    initDefault?: boolean;
    templateId?: string;
    importRubyJson?: string;
  }) => Promise<void>;
  onRunPersonaAnalyzer: (taskId?: string) => Promise<void>;
  onCancelPersonaAnalyzer: () => Promise<void>;
  onUpdatePersonaDossierEntry: (payload: {
    entryId: string;
    title?: string;
    content?: string;
    group?: TheaterPersonaDossierGroup;
    enabled?: boolean;
    constant?: boolean;
    extraKeys?: string[];
    delete?: boolean;
  }) => Promise<void>;
  onUpdateSessionCast?: (payload: {
    guestCardIds?: string[];
    speakerVoiceMap?: Record<string, string>;
  }) => void | Promise<void>;
  onOpenStatusDockFromNotes: () => void;
}

const NOOP_ASYNC = async () => {};
const NOOP_VOID = () => {};

const DEFAULT_HANDLERS: TheaterMemoryHandlers = {
  setNotePersonaDraft: NOOP_VOID,
  setNoteUserNameOverrideDraft: NOOP_VOID,
  onUpdateMemoryTables: NOOP_ASYNC,
  onRefreshMemoryTables: NOOP_ASYNC,
  onArchiveBatch: NOOP_ASYNC,
  onConsolidateChronicles: NOOP_ASYNC,
  onToggleChronicleHide: NOOP_ASYNC,
  onSaveChronicleEdit: NOOP_ASYNC,
  onPromoteChronicle: NOOP_ASYNC,
  onDeleteChronicle: NOOP_ASYNC,
  onSummarizeCurrentSession: NOOP_ASYNC,
  onSaveStoryNotes: NOOP_ASYNC,
  onUpdatePersonaAnalyzer: NOOP_ASYNC,
  onRunPersonaAnalyzer: NOOP_ASYNC,
  onCancelPersonaAnalyzer: NOOP_ASYNC,
  onUpdatePersonaDossierEntry: NOOP_ASYNC,
  onUpdateSessionCast: NOOP_ASYNC,
  onOpenStatusDockFromNotes: NOOP_VOID,
};

let boundHandlers: TheaterMemoryHandlers = DEFAULT_HANDLERS;

function createInitialMemoryState(): TheaterMemoryState {
  return {
    consciousnessSavingLocal: false,
    savingMemoryTables: false,
    refreshingMemoryTables: false,
    noteAuthorDraft: "",
    noteDepthDraft: 4,
    noteRoleDraft: "system",
    noteSummaryDraft: "",
    compactionDraft: { ...DEFAULT_COMPACTION_DRAFT },
    archivingBatch: false,
    consolidatingChronicles: false,
    editingChronicleId: null,
    editingChronicleTitle: "",
    editingChronicleContent: "",
    savingNotes: false,
    summarizingSession: false,
    notePersonaDraft: "",
    noteUserNameOverrideDraft: "",
    personaAnalyzerRunning: false,
    personaAnalyzerCancelling: false,
    personaAnalyzerSaving: false,
    branchChronicleStats: EMPTY_BRANCH_CHRONICLE_STATS,
    availableGuestCards: [],
    guestCardIds: undefined,
    speakerVoiceMap: undefined,
  };
}

const baseStore = createTheaterStore<TheaterMemoryState>(createInitialMemoryState);

const theaterMemorySetters = {
  setConsciousnessSavingLocal: makeStoreFieldSetter(baseStore, "consciousnessSavingLocal"),
  setSavingMemoryTables: makeStoreFieldSetter(baseStore, "savingMemoryTables"),
  setRefreshingMemoryTables: makeStoreFieldSetter(baseStore, "refreshingMemoryTables"),
  setNoteAuthorDraft: makeStoreFieldSetter(baseStore, "noteAuthorDraft"),
  setNoteDepthDraft: makeStoreFieldSetter(baseStore, "noteDepthDraft"),
  setNoteRoleDraft: makeStoreFieldSetter(baseStore, "noteRoleDraft"),
  setNoteSummaryDraft: makeStoreFieldSetter(baseStore, "noteSummaryDraft"),
  setCompactionDraft: makeStoreFieldSetter(baseStore, "compactionDraft"),
  setArchivingBatch: makeStoreFieldSetter(baseStore, "archivingBatch"),
  setConsolidatingChronicles: makeStoreFieldSetter(baseStore, "consolidatingChronicles"),
  setEditingChronicleId: makeStoreFieldSetter(baseStore, "editingChronicleId"),
  setEditingChronicleTitle: makeStoreFieldSetter(baseStore, "editingChronicleTitle"),
  setEditingChronicleContent: makeStoreFieldSetter(baseStore, "editingChronicleContent"),
  setSavingNotes: makeStoreFieldSetter(baseStore, "savingNotes"),
  setSummarizingSession: makeStoreFieldSetter(baseStore, "summarizingSession"),
};

export const theaterMemoryStore = {
  ...baseStore,
  ...theaterMemorySetters,

  bindHandlers(handlers: TheaterMemoryHandlers): void {
    boundHandlers = handlers;
  },

  getHandlers(): TheaterMemoryHandlers {
    return boundHandlers;
  },

  reset(): void {
    boundHandlers = DEFAULT_HANDLERS;
    baseStore.reset();
  },
};

export const useTheaterMemoryStore = createTheaterStoreHook(baseStore);

export function useSyncTheaterMemoryBridge(
  projection: Pick<
    TheaterMemoryState,
    | "notePersonaDraft"
    | "noteUserNameOverrideDraft"
    | "personaAnalyzerRunning"
    | "personaAnalyzerCancelling"
    | "personaAnalyzerSaving"
    | "branchChronicleStats"
    | "availableGuestCards"
    | "guestCardIds"
    | "speakerVoiceMap"
  >,
  handlers: TheaterMemoryHandlers,
): void {
  useLayoutEffect(() => {
    theaterMemoryStore.bindHandlers(handlers);
  });
  useLayoutEffect(() => {
    theaterMemoryStore.setState(projection);
  }, [
    projection.notePersonaDraft,
    projection.noteUserNameOverrideDraft,
    projection.personaAnalyzerRunning,
    projection.personaAnalyzerCancelling,
    projection.personaAnalyzerSaving,
    projection.branchChronicleStats,
    projection.availableGuestCards,
    projection.guestCardIds,
    projection.speakerVoiceMap,
  ]);
}
