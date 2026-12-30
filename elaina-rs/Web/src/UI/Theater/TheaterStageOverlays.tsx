import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  resolveCardExpressionSprite,
  theaterApi,
} from "../../Service/theaterApi";
import { theaterFoley } from "./theaterFoley";
import {
  classifyCardOpenings,
  pickRecommendedDefaultGreetingIndex,
  type ClassifiedOpeningGreeting,
} from "./openingGreetings";
import {
  resolveLocalGalleryOverride,
  setActiveLocalGalleryFiles,
  setGalleryAutoCacheEnabled,
} from "./cardGallery";
import {
  TheaterChapterJumpModal,
  TheaterContextMenu,
  TheaterDeleteChapterModal,
  TheaterSelectionPopover,
  TheaterShortcutsHelpModal,
  type TheaterChapterIndexEntry,
  type TheaterPendingDeleteChapter,
} from "./TheaterInteractionOverlays";
import { formatRelativeTimeShort, toRomanNumeral } from "./theaterReadingHelpers";
import {
  selectCanUseTts,
  shallowEqual,
  theaterCatalogStore,
  theaterMemoryStore,
  theaterOverlayStore,
  theaterReaderStore,
  theaterSessionStore,
  theaterVisualStore,
  useTheaterCatalogStore,
  useTheaterMemoryStore,
  useTheaterOverlayStore,
  useTheaterReaderStore,
  useTheaterSessionStore,
  useTheaterVisualStore,
} from "./stores";

const TheaterBranchTree = React.lazy(() =>
  import("./TheaterBranchTree").then((m) => ({ default: m.TheaterBranchTree })),
);
const TheaterCodexView = React.lazy(() =>
  import("./TheaterCodexView").then((m) => ({ default: m.TheaterCodexView })),
);
const TheaterCardWorkshop = React.lazy(() =>
  import("./TheaterCardWorkshop").then((m) => ({ default: m.TheaterCardWorkshop })),
);
const TheaterCatalogDrawer = React.lazy(() =>
  import("./overlays/TheaterCatalogDrawer").then((m) => ({ default: m.TheaterCatalogDrawer })),
);
const TheaterNotesDrawer = React.lazy(() =>
  import("./overlays/TheaterNotesDrawer").then((m) => ({ default: m.TheaterNotesDrawer })),
);
const TheaterConsciousnessDrawer = React.lazy(() =>
  import("./overlays/TheaterConsciousnessDrawer").then((m) => ({
    default: m.TheaterConsciousnessDrawer,
  })),
);
const TheaterCgStudioModal = React.lazy(() =>
  import("./overlays/TheaterCgStudioModal").then((m) => ({ default: m.TheaterCgStudioModal })),
);
const TheaterWideStatusModal = React.lazy(() =>
  import("./overlays/TheaterWideStatusModal").then((m) => ({ default: m.TheaterWideStatusModal })),
);
const TheaterOpeningPickerModal = React.lazy(() =>
  import("./overlays/TheaterOpeningPickerModal").then((m) => ({
    default: m.TheaterOpeningPickerModal,
  })),
);
const TheaterGalleryModal = React.lazy(() =>
  import("./overlays/TheaterGalleryModal").then((m) => ({
    default: m.TheaterGalleryModal,
  })),
);
const TheaterLightboxOverlay = React.lazy(() =>
  import("./overlays/TheaterGalleryModal").then((m) => ({
    default: m.TheaterLightboxOverlay,
  })),
);
const TheaterPresetTuningDrawer = React.lazy(() =>
  import("./overlays/TheaterPresetTuningDrawer").then((m) => ({
    default: m.TheaterPresetTuningDrawer,
  })),
);
const TheaterSyncModal = React.lazy(() =>
  import("./overlays/TheaterSyncModal").then((m) => ({
    default: m.TheaterSyncModal,
  })),
);

export interface TheaterStageOverlaysProps {
  workshopDirtyRef: React.MutableRefObject<boolean>;
  // Branch tree actions
  onBranchTreeSelect: (nodeId: string, previewOnly: boolean) => void;
  onBranchTreeDelete: (nodeId: string) => void;
  onForkNode?: (nodeId: string) => void | Promise<void>;
  // Chapter navigator & deletion modals
  chapterIndexEntries: TheaterChapterIndexEntry[];
  deletingChapter: boolean;
  onJumpToPage: (idx: number) => void;
  onRequestDeleteChapter: (entry: TheaterChapterIndexEntry) => void;
  pendingDeleteChapter: TheaterPendingDeleteChapter | null;
  setPendingDeleteChapter: React.Dispatch<React.SetStateAction<TheaterPendingDeleteChapter | null>>;
  onDeleteTreeNode: (nodeId: string, mode?: "single" | "prune") => Promise<void>;
  // Opening picker data & switch action
  classifiedActiveOpenings: ClassifiedOpeningGreeting[];
  currentOpeningGreetingIndex: number;
  switchingGreeting: boolean;
  onSwitchOpeningGreeting: (idx: number) => Promise<void>;
  // Text selection popover actions
  snippetSpeaking: boolean;
  onCopyText: (text: string, noticeMsg: string) => Promise<void>;
  onQuoteSelectionToComposer: (text: string) => void;
  onRewriteSelectionWithDirector: (text: string) => void;
  onAppendSelectionToNotes: (text: string) => Promise<void>;
  onAddSelectionToWorldbook: (text: string) => void;
  onSpeakSelectionSnippet: (text: string) => Promise<void>;
  // Sync completion callback
  onSyncCompleted: () => void;
}

const CatalogDrawerMounted: React.FC = () => {
  const sessionSlice = useTheaterSessionStore(
    (s) => ({
      cards: s.cards,
      sessions: s.sessions,
      activeSession: s.activeSession,
      activeCard: s.activeCard,
      theaterSnapshot: s.theaterSnapshot,
    }),
    shallowEqual,
  );
  const catalogSlice = useTheaterCatalogStore(
    (s) => ({
      drawerSearch: s.drawerSearch,
      bookcaseData: s.bookcaseData,
      expandedCardIds: s.expandedCardIds,
      greetingSelections: s.greetingSelections,
      editingVoiceCardId: s.editingVoiceCardId,
      voiceDraftMode: s.voiceDraftMode,
      voiceDraftModel: s.voiceDraftModel,
      voiceDraftLang: s.voiceDraftLang,
      voiceDraftRefAudio: s.voiceDraftRefAudio,
      confirmDeleteSessionId: s.confirmDeleteSessionId,
      renamingSessionId: s.renamingSessionId,
      renameSessionDraft: s.renameSessionDraft,
      confirmDeleteCardId: s.confirmDeleteCardId,
    }),
    shallowEqual,
  );
  const catalogHandlers = theaterCatalogStore.getHandlers();
  const sessionHandlers = theaterSessionStore.getHandlers();

  return (
    <React.Suspense fallback={null}>
      <TheaterCatalogDrawer
        cards={sessionSlice.cards}
        sessions={sessionSlice.sessions}
        activeSession={sessionSlice.activeSession}
        activeCard={sessionSlice.activeCard}
        theaterSnapshot={sessionSlice.theaterSnapshot}
        fileInputRef={catalogHandlers.fileInputRef}
        drawerSearch={catalogSlice.drawerSearch}
        setDrawerSearch={theaterCatalogStore.setDrawerSearch}
        bookcaseData={catalogSlice.bookcaseData}
        expandedCardIds={catalogSlice.expandedCardIds}
        setExpandedCardIds={catalogHandlers.setExpandedCardIds}
        greetingSelections={catalogSlice.greetingSelections}
        setGreetingSelections={catalogHandlers.setGreetingSelections}
        editingVoiceCardId={catalogSlice.editingVoiceCardId}
        setEditingVoiceCardId={catalogHandlers.setEditingVoiceCardId}
        voiceDraftMode={catalogSlice.voiceDraftMode}
        setVoiceDraftMode={catalogHandlers.setVoiceDraftMode}
        voiceDraftModel={catalogSlice.voiceDraftModel}
        setVoiceDraftModel={catalogHandlers.setVoiceDraftModel}
        voiceDraftLang={catalogSlice.voiceDraftLang}
        setVoiceDraftLang={catalogHandlers.setVoiceDraftLang}
        voiceDraftRefAudio={catalogSlice.voiceDraftRefAudio}
        setVoiceDraftRefAudio={catalogHandlers.setVoiceDraftRefAudio}
        confirmDeleteSessionId={catalogSlice.confirmDeleteSessionId}
        setConfirmDeleteSessionId={catalogHandlers.setConfirmDeleteSessionId}
        renamingSessionId={catalogSlice.renamingSessionId}
        setRenamingSessionId={catalogHandlers.setRenamingSessionId}
        renameSessionDraft={catalogSlice.renameSessionDraft}
        setRenameSessionDraft={catalogHandlers.setRenameSessionDraft}
        confirmDeleteCardId={catalogSlice.confirmDeleteCardId}
        setConfirmDeleteCardId={catalogHandlers.setConfirmDeleteCardId}
        resolveCardThumbPath={(card) => resolveCardExpressionSprite(card, "gentle")}
        formatRelativeTimeShort={formatRelativeTimeShort}
        onClose={() => theaterOverlayStore.setDrawerOpen(false)}
        onImportFiles={catalogHandlers.onImportFiles}
        onToggleMemoryScope={catalogHandlers.onToggleMemoryScope}
        onToggleFlowback={catalogHandlers.onToggleFlowback}
        onSessionUpdated={sessionHandlers.setActiveSession}
        onRefreshCatalog={catalogHandlers.onRefreshCatalog}
        onSelectSession={catalogHandlers.onSelectSession}
        onCreateSessionForCard={catalogHandlers.onCreateSessionForCard}
        onEnsureFullCard={catalogHandlers.onEnsureFullCard}
        onOpenOpeningPicker={(card) => {
          if (card.isSummary && catalogHandlers.onEnsureFullCard) {
            void catalogHandlers.onEnsureFullCard(card.id).then((full) => {
              theaterOverlayStore.setOpeningPickerState({
                card: full ?? card,
                mode: "pick_for_new",
              });
            });
          } else {
            theaterOverlayStore.setOpeningPickerState({ card, mode: "pick_for_new" });
          }
        }}
        onRenameSession={catalogHandlers.onRenameSession}
        onDeleteSession={catalogHandlers.onDeleteSession}
        onDeleteCard={catalogHandlers.onDeleteCard}
        onSaveCardVoice={catalogHandlers.onSaveCardVoice}
        onImportJsonlForCard={catalogHandlers.onImportJsonlForCard}
        onExportSessionJsonl={catalogHandlers.onExportSessionJsonl}
        onExportSessionLightNovel={catalogHandlers.onExportSessionLightNovel}
        onShowNotice={theaterOverlayStore.showNotice}
      />
    </React.Suspense>
  );
};

const CatalogDrawerSlot: React.FC = React.memo(() => {
  const drawerOpen = useTheaterOverlayStore((s) => s.drawerOpen);
  if (!drawerOpen) return null;
  return <CatalogDrawerMounted />;
});

interface BranchTreeSlotProps {
  deletingChapter: boolean;
  onBranchTreeSelect: (nodeId: string, previewOnly: boolean) => void;
  onBranchTreeDelete: (nodeId: string) => void;
  onForkNode?: (nodeId: string) => void | Promise<void>;
}

const BranchTreeMounted: React.FC<BranchTreeSlotProps> = ({
  deletingChapter,
  onBranchTreeSelect,
  onBranchTreeDelete,
  onForkNode,
}) => {
  const { activeSession, storyNodes, currentStoryNode, sending } = useTheaterSessionStore(
    (s) => ({
      activeSession: s.activeSession,
      storyNodes: s.storyNodes,
      currentStoryNode: s.currentStoryNode,
      sending: s.sending,
    }),
    shallowEqual,
  );
  if (!activeSession) return null;

  return (
    <div
      onClick={() => {
        theaterFoley.playDrawerRustle();
        theaterOverlayStore.setBacklogOpen(false);
      }}
      className="absolute inset-0 z-40 flex justify-end bg-[#1D1714]/28"
    >
      <aside
        onClick={(e) => e.stopPropagation()}
        className="parchment-page theater-subpanel relative h-full w-[430px] max-w-[94vw] border-l border-[#C5A265]/65 p-5 flex flex-col gap-3 shadow-[-14px_0_40px_rgba(68,50,30,0.22)] text-[#2F231D]"
      >
        <div className="flex items-center justify-between border-b border-[#C5A265]/35 pb-3">
          <div className="flex items-baseline gap-2">
            <h2
              style={{ fontFamily: "var(--font-display)" }}
              className="text-base font-semibold text-[#2F231D]"
            >
              篇章分支树
            </h2>
            <span className="text-[11px] text-[#8E6F42]">共 {storyNodes.length} 个节点</span>
          </div>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playDrawerRustle();
              theaterOverlayStore.setBacklogOpen(false);
            }}
            className="text-[#6F6256] hover:text-[#2F231D] text-xs font-medium cursor-pointer"
          >
            关闭 ✕
          </button>
        </div>

        <React.Suspense
          fallback={
            <div className="flex h-40 items-center justify-center text-xs text-[#7D6E5F]">
              正在展开脉络树…
            </div>
          }
        >
          <TheaterBranchTree
            nodes={storyNodes}
            activeLeafId={activeSession.activeLeafId}
            currentPageNodeId={currentStoryNode?.id}
            busy={sending || deletingChapter}
            onSelectNode={onBranchTreeSelect}
            onDeleteNode={onBranchTreeDelete}
            onForkNode={onForkNode}
          />
        </React.Suspense>
      </aside>
    </div>
  );
};

const BranchTreeSlot: React.FC<BranchTreeSlotProps> = React.memo((props) => {
  const backlogOpen = useTheaterOverlayStore((s) => s.backlogOpen);
  if (!backlogOpen) return null;
  return <BranchTreeMounted {...props} />;
});

const ConsciousnessDrawerMounted: React.FC = () => {
  const { activeSession, availableModelGroups } = useTheaterSessionStore(
    (s) => ({
      activeSession: s.activeSession,
      availableModelGroups: s.availableModelGroups,
    }),
    shallowEqual,
  );
  const { personaAnalyzerRunning, personaAnalyzerCancelling, personaAnalyzerSaving } =
    useTheaterMemoryStore(
      (s) => ({
        personaAnalyzerRunning: s.personaAnalyzerRunning,
        personaAnalyzerCancelling: s.personaAnalyzerCancelling,
        personaAnalyzerSaving: s.personaAnalyzerSaving,
      }),
      shallowEqual,
    );
  if (!activeSession) return null;
  const handlers = theaterMemoryStore.getHandlers();

  return (
    <React.Suspense fallback={null}>
      <TheaterConsciousnessDrawer
        activeSession={activeSession}
        availableModelGroups={availableModelGroups}
        running={personaAnalyzerRunning}
        cancelling={personaAnalyzerCancelling}
        saving={personaAnalyzerSaving}
        onClose={() => theaterOverlayStore.setConsciousnessOpen(false)}
        onUpdateAnalyzer={handlers.onUpdatePersonaAnalyzer}
        onRunAnalyzer={handlers.onRunPersonaAnalyzer}
        onCancelAnalyzer={handlers.onCancelPersonaAnalyzer}
        onUpdateDossierEntry={handlers.onUpdatePersonaDossierEntry}
        onShowNotice={theaterOverlayStore.showNotice}
      />
    </React.Suspense>
  );
};

const ConsciousnessDrawerSlot: React.FC = React.memo(() => {
  const consciousnessOpen = useTheaterOverlayStore((s) => s.consciousnessOpen);
  if (!consciousnessOpen) return null;
  return <ConsciousnessDrawerMounted />;
});

interface NotesDrawerSlotProps {
  currentOpeningGreetingIndex: number;
}

const NotesDrawerMounted: React.FC<NotesDrawerSlotProps> = ({ currentOpeningGreetingIndex }) => {
  const notesTab = useTheaterOverlayStore((s) => s.notesTab);
  const hasStatusDossierContent = useTheaterReaderStore((s) => s.hasStatusDossierContent);
  const sessionSlice = useTheaterSessionStore(
    (s) => ({
      activeSession: s.activeSession,
      activeCard: s.activeCard,
      storyNodes: s.storyNodes,
      theaterSnapshot: s.theaterSnapshot,
      totalPages: s.totalPages,
      sending: s.sending,
      effectiveModel: s.effectiveModel,
      availableModelGroups: s.availableModelGroups,
    }),
    shallowEqual,
  );
  const mem = useTheaterMemoryStore(
    (s) => ({
      branchChronicleStats: s.branchChronicleStats,
      compactionDraft: s.compactionDraft,
      archivingBatch: s.archivingBatch,
      consolidatingChronicles: s.consolidatingChronicles,
      editingChronicleId: s.editingChronicleId,
      editingChronicleTitle: s.editingChronicleTitle,
      editingChronicleContent: s.editingChronicleContent,
      savingMemoryTables: s.savingMemoryTables,
      refreshingMemoryTables: s.refreshingMemoryTables,
      savingNotes: s.savingNotes,
      summarizingSession: s.summarizingSession,
      notePersonaDraft: s.notePersonaDraft,
      noteUserNameOverrideDraft: s.noteUserNameOverrideDraft,
      noteDepthDraft: s.noteDepthDraft,
      noteRoleDraft: s.noteRoleDraft,
      noteAuthorDraft: s.noteAuthorDraft,
      noteSummaryDraft: s.noteSummaryDraft,
      availableGuestCards: s.availableGuestCards,
      guestCardIds: s.guestCardIds,
      speakerVoiceMap: s.speakerVoiceMap,
    }),
    shallowEqual,
  );
  if (!sessionSlice.activeSession) return null;
  const handlers = theaterMemoryStore.getHandlers();

  const activeOpeningText = (() => {
    const card = sessionSlice.activeCard;
    const session = sessionSlice.activeSession;
    const rawGreetingAt = (idx: number): string =>
      idx > 0 ? (card?.alternateGreetings?.[idx - 1] ?? "") : (card?.firstMes ?? "");
    const rootNode =
      sessionSlice.storyNodes.find((n) => !n.parentId) ?? sessionSlice.storyNodes[0] ?? null;
    const rootTurn = rootNode?.stageTurn ?? session.turns?.[0] ?? null;
    const rootTurnText =
      rootTurn?.rawOutput?.trim() ||
      rootTurn?.beats
        ?.map((b) => b.displayText)
        .filter(Boolean)
        .join("\n")
        .trim() ||
      "";
    if (typeof session.greetingIndex === "number" && card) {
      const raw = rawGreetingAt(session.greetingIndex).trim();
      if (raw) return raw;
    }
    if (card && currentOpeningGreetingIndex > 0) {
      const raw = rawGreetingAt(currentOpeningGreetingIndex).trim();
      if (raw) return raw;
    }
    if (rootTurnText) {
      // Preserve unexpanded `{{user}}` trigger tokens when the opening turn came from `firstMes`.
      const firstMes = card?.firstMes?.trim() ?? "";
      if (firstMes && !rootTurnText.includes("{{user}}") && firstMes.includes("{{user}}")) {
        const probe = firstMes
          .replace(/\{\{\s*(?:user|char)\s*\}\}/gi, "")
          .replace(/\s+/g, " ")
          .trim()
          .slice(0, 24);
        if (probe.length >= 6 && rootTurnText.replace(/\s+/g, " ").includes(probe)) {
          return firstMes;
        }
      }
      return rootTurnText;
    }
    const fallbackRaw = rawGreetingAt(currentOpeningGreetingIndex).trim();
    return fallbackRaw || null;
  })();

  return (
    <React.Suspense fallback={null}>
      <TheaterNotesDrawer
        activeSession={sessionSlice.activeSession}
        activeCard={sessionSlice.activeCard}
        openingText={activeOpeningText}
        theaterSnapshot={sessionSlice.theaterSnapshot}
        notesTab={notesTab}
        setNotesTab={theaterOverlayStore.setNotesTab}
        totalPages={sessionSlice.totalPages}
        sending={sessionSlice.sending}
        effectiveModel={sessionSlice.effectiveModel}
        availableModelGroups={sessionSlice.availableModelGroups}
        branchChronicleStats={mem.branchChronicleStats}
        compactionDraft={mem.compactionDraft}
        setCompactionDraft={theaterMemoryStore.setCompactionDraft}
        archivingBatch={mem.archivingBatch}
        consolidatingChronicles={mem.consolidatingChronicles}
        editingChronicleId={mem.editingChronicleId}
        setEditingChronicleId={theaterMemoryStore.setEditingChronicleId}
        editingChronicleTitle={mem.editingChronicleTitle}
        setEditingChronicleTitle={theaterMemoryStore.setEditingChronicleTitle}
        editingChronicleContent={mem.editingChronicleContent}
        setEditingChronicleContent={theaterMemoryStore.setEditingChronicleContent}
        savingMemoryTables={mem.savingMemoryTables}
        refreshingMemoryTables={mem.refreshingMemoryTables}
        savingNotes={mem.savingNotes}
        summarizingSession={mem.summarizingSession}
        notePersonaDraft={mem.notePersonaDraft}
        setNotePersonaDraft={handlers.setNotePersonaDraft}
        noteUserNameOverrideDraft={mem.noteUserNameOverrideDraft}
        setNoteUserNameOverrideDraft={handlers.setNoteUserNameOverrideDraft}
        noteDepthDraft={mem.noteDepthDraft}
        setNoteDepthDraft={theaterMemoryStore.setNoteDepthDraft}
        noteRoleDraft={mem.noteRoleDraft}
        setNoteRoleDraft={theaterMemoryStore.setNoteRoleDraft}
        noteAuthorDraft={mem.noteAuthorDraft}
        setNoteAuthorDraft={theaterMemoryStore.setNoteAuthorDraft}
        noteSummaryDraft={mem.noteSummaryDraft}
        setNoteSummaryDraft={theaterMemoryStore.setNoteSummaryDraft}
        onClose={() => theaterOverlayStore.setNotesOpen(false)}
        onOpenCodexSection={(sec) => {
          theaterOverlayStore.setState({
            notesOpen: false,
            codexInitialSection: sec,
            codexOpen: true,
          });
        }}
        onUpdateMemoryTables={handlers.onUpdateMemoryTables}
        onRefreshMemoryTables={handlers.onRefreshMemoryTables}
        onArchiveBatch={handlers.onArchiveBatch}
        onConsolidateChronicles={handlers.onConsolidateChronicles}
        onToggleChronicleHide={handlers.onToggleChronicleHide}
        onSaveChronicleEdit={handlers.onSaveChronicleEdit}
        onPromoteChronicle={handlers.onPromoteChronicle}
        onDeleteChronicle={handlers.onDeleteChronicle}
        onSummarizeCurrentSession={handlers.onSummarizeCurrentSession}
        onSaveStoryNotes={handlers.onSaveStoryNotes}
        hasCardStatusBar={hasStatusDossierContent}
        onOpenStatusDock={handlers.onOpenStatusDockFromNotes}
        availableGuestCards={mem.availableGuestCards}
        guestCardIds={mem.guestCardIds}
        speakerVoiceMap={mem.speakerVoiceMap}
        onUpdateSessionCast={handlers.onUpdateSessionCast}
        onShowNotice={theaterOverlayStore.showNotice}
      />
    </React.Suspense>
  );
};

const NotesDrawerSlot: React.FC<NotesDrawerSlotProps> = React.memo(
  ({ currentOpeningGreetingIndex }) => {
    const notesOpen = useTheaterOverlayStore((s) => s.notesOpen);
    if (!notesOpen) return null;
    return <NotesDrawerMounted currentOpeningGreetingIndex={currentOpeningGreetingIndex} />;
  },
);

interface WorkshopSlotProps {
  workshopDirtyRef: React.MutableRefObject<boolean>;
}

const WorkshopMounted: React.FC<WorkshopSlotProps> = ({ workshopDirtyRef }) => {
  const { cards, activeCard, effectiveProvider, effectiveModel, isMobileRuntime } =
    useTheaterSessionStore(
      (s) => ({
        cards: s.cards,
        activeCard: s.activeCard,
        effectiveProvider: s.effectiveProvider,
        effectiveModel: s.effectiveModel,
        isMobileRuntime: s.isMobileRuntime,
      }),
      shallowEqual,
    );
  if (isMobileRuntime) return null;
  const catalogHandlers = theaterCatalogStore.getHandlers();

  return (
    <div className="theater-mobile-fullscreen-overlay absolute inset-0 z-40 shadow-[0_14px_40px_rgba(68,50,30,0.24)]">
      <React.Suspense
        fallback={
          <div className="parchment-page theater-subpanel flex h-full w-full items-center justify-center rounded-2xl border border-[#C5A265]/45 text-xs text-[#7D6E5F]">
            正在打开写卡工坊…
          </div>
        }
      >
        <TheaterCardWorkshop
          cards={cards}
          initialCardId={activeCard?.id ?? null}
          effectiveProvider={effectiveProvider}
          effectiveModel={effectiveModel}
          onRefreshState={catalogHandlers.onRefreshCatalog}
          onEnsureFullCard={catalogHandlers.onEnsureFullCard}
          onHotPlaytest={async (card) => {
            const ok = await catalogHandlers.onHotPlaytestCard(card);
            if (ok) {
              theaterOverlayStore.setWorkshopOpen(false);
              workshopDirtyRef.current = false;
            }
          }}
          onDirtyChange={(isDirty) => {
            workshopDirtyRef.current = isDirty;
          }}
          onClose={() => {
            workshopDirtyRef.current = false;
            theaterOverlayStore.setWorkshopOpen(false);
          }}
        />
      </React.Suspense>
    </div>
  );
};

const WorkshopSlot: React.FC<WorkshopSlotProps> = React.memo(({ workshopDirtyRef }) => {
  const workshopOpen = useTheaterOverlayStore((s) => s.workshopOpen);
  if (!workshopOpen) return null;
  return <WorkshopMounted workshopDirtyRef={workshopDirtyRef} />;
});

const CodexMounted: React.FC = () => {
  const codexSlice = useTheaterOverlayStore(
    (s) => ({
      codexInitialSection: s.codexInitialSection,
      codexInitialPresetSubTab: s.codexInitialPresetSubTab,
      codexInitialWorldbookSeed: s.codexInitialWorldbookSeed,
      codexInitialWorldbookJump: s.codexInitialWorldbookJump,
      codexInitialModelTarget: s.codexInitialModelTarget,
    }),
    shallowEqual,
  );
  const { theaterSnapshot, activeSession, activeCard } = useTheaterSessionStore(
    (s) => ({
      theaterSnapshot: s.theaterSnapshot,
      activeSession: s.activeSession,
      activeCard: s.activeCard,
    }),
    shallowEqual,
  );
  const catalogHandlers = theaterCatalogStore.getHandlers();
  const sessionHandlers = theaterSessionStore.getHandlers();

  return (
    <div className="theater-mobile-fullscreen-overlay absolute inset-0 z-40 shadow-[0_14px_40px_rgba(68,50,30,0.24)]">
      <React.Suspense
        fallback={
          <div className="parchment-page theater-subpanel flex h-full w-full items-center justify-center rounded-2xl border border-[#C5A265]/45 text-xs text-[#7D6E5F]">
            正在打开藏书阁…
          </div>
        }
      >
        <TheaterCodexView
          snapshot={theaterSnapshot}
          activeSession={activeSession}
          activeCard={activeCard}
          initialSection={codexSlice.codexInitialSection}
          initialPresetSubTab={codexSlice.codexInitialPresetSubTab}
          initialWorldbookSeed={codexSlice.codexInitialWorldbookSeed}
          initialWorldbookJump={codexSlice.codexInitialWorldbookJump}
          initialModelTarget={codexSlice.codexInitialModelTarget}
          onRefreshState={catalogHandlers.onRefreshCatalog}
          onSessionUpdated={(updated) => sessionHandlers.setActiveSession(updated)}
          onClose={() => {
            theaterFoley.playDrawerRustle();
            theaterOverlayStore.closeCodex();
          }}
        />
      </React.Suspense>
    </div>
  );
};

const CodexSlot: React.FC = React.memo(() => {
  const codexOpen = useTheaterOverlayStore((s) => s.codexOpen);
  if (!codexOpen) return null;
  return <CodexMounted />;
});

const CgStudioMounted: React.FC = () => {
  const sessionSlice = useTheaterSessionStore(
    (s) => ({
      activeSession: s.activeSession,
      displayedStageTurn: s.displayedStageTurn,
      displayedPageNumber: s.displayedPageNumber,
      availableModelGroups: s.availableModelGroups,
    }),
    shallowEqual,
  );
  const vis = useTheaterVisualStore(
    (s) => ({
      drawingDraft: s.drawingDraft,
      compatibleDrawingProviders: s.compatibleDrawingProviders,
      globalImagePrimary: s.globalImagePrimary,
      cgPromptDraft: s.cgPromptDraft,
      cgPromptUsedLlm: s.cgPromptUsedLlm,
      cgPromptWarning: s.cgPromptWarning,
      cgDraftingPrompt: s.cgDraftingPrompt,
      cgGenerating: s.cgGenerating,
      savingDrawingCfg: s.savingDrawingCfg,
      extractingVisualDna: s.extractingVisualDna,
      inlinePlanning: s.inlinePlanning,
      inlineRenderingAll: s.inlineRenderingAll,
      inlineIllustrationCount: s.inlineIllustrationCount,
      inlinePendingCount: s.inlinePendingCount,
    }),
    shallowEqual,
  );
  const handlers = theaterVisualStore.getHandlers();

  return (
    <React.Suspense fallback={null}>
      <TheaterCgStudioModal
        displayedPageRoman={toRomanNumeral(sessionSlice.displayedPageNumber)}
        hasExistingCg={Boolean(sessionSlice.displayedStageTurn?.cgPath)}
        drawingDraft={vis.drawingDraft}
        setDrawingDraft={handlers.setDrawingDraft}
        compatibleDrawingProviders={vis.compatibleDrawingProviders}
        availableChatModelGroups={sessionSlice.availableModelGroups}
        summaryModelHint={
          sessionSlice.activeSession?.compaction?.summaryProvider &&
          sessionSlice.activeSession?.compaction?.summaryModel
            ? `${sessionSlice.activeSession.compaction.summaryProvider} / ${sessionSlice.activeSession.compaction.summaryModel}`
            : null
        }
        globalImagePrimary={vis.globalImagePrimary}
        cgPromptDraft={vis.cgPromptDraft}
        setCgPromptDraft={handlers.setCgPromptDraft}
        cgPromptUsedLlm={vis.cgPromptUsedLlm}
        cgPromptWarning={vis.cgPromptWarning}
        cgDraftingPrompt={vis.cgDraftingPrompt}
        cgGenerating={vis.cgGenerating}
        savingDrawingCfg={vis.savingDrawingCfg}
        extractingVisualDna={vis.extractingVisualDna}
        inlinePlanning={vis.inlinePlanning}
        inlineRenderingAll={vis.inlineRenderingAll}
        inlineIllustrationCount={vis.inlineIllustrationCount}
        inlinePendingCount={vis.inlinePendingCount}
        onDraftPrompt={handlers.onDraftCgPrompt}
        onSaveConfig={handlers.onSaveDrawingConfig}
        onExtractVisualDna={handlers.onExtractVisualDna}
        onGenerateCg={handlers.onGenerateCg}
        onPlanInlineIllustrations={handlers.onPlanInlineIllustrations}
        onRenderAllInlineIllustrations={handlers.onRenderAllInlineIllustrations}
        onClose={() => handlers.setCgStudioOpen(false)}
      />
    </React.Suspense>
  );
};

const CgStudioSlot: React.FC = React.memo(() => {
  const cgStudioOpen = useTheaterVisualStore((s) => s.cgStudioOpen);
  if (!cgStudioOpen) return null;
  return <CgStudioMounted />;
});

const WideStatusModalMounted: React.FC = () => {
  const readerSlice = useTheaterReaderStore(
    (s) => ({
      hasStatusDossierContent: s.hasStatusDossierContent,
      leftDossierView: s.leftDossierView,
      totalFrontispieceStatusFields: s.totalFrontispieceStatusFields,
      frontispieceStatusBlocks: s.frontispieceStatusBlocks,
      statusWidgets: s.statusWidgets,
      widgetSeedContext: s.widgetSeedContext,
    }),
    shallowEqual,
  );
  const sessionSlice = useTheaterSessionStore(
    (s) => ({
      activeSession: s.activeSession,
      displayedStageTurn: s.displayedStageTurn,
      activeCard: s.activeCard,
      effectiveRenderPipeline: s.effectiveRenderPipeline,
    }),
    shallowEqual,
  );
  if (!readerSlice.hasStatusDossierContent || !readerSlice.widgetSeedContext) return null;
  const sessionHandlers = theaterSessionStore.getHandlers();

  return (
    <React.Suspense fallback={null}>
      <TheaterWideStatusModal
        sessionId={sessionSlice.activeSession?.id ?? null}
        turnId={sessionSlice.displayedStageTurn?.id ?? "init"}
        cardName={sessionSlice.activeCard?.name ?? "本幕"}
        effectiveRenderPipeline={sessionSlice.effectiveRenderPipeline}
        leftDossierView={readerSlice.leftDossierView}
        setLeftDossierView={theaterReaderStore.setLeftDossierView}
        totalFields={readerSlice.totalFrontispieceStatusFields}
        frontispieceStatusBlocks={readerSlice.frontispieceStatusBlocks}
        statusWidgets={readerSlice.statusWidgets}
        widgetSeedContext={readerSlice.widgetSeedContext}
        onClose={() => theaterOverlayStore.setWideWidgetModalOpen(false)}
        onOpenCompactionSettings={() => {
          theaterOverlayStore.setState({
            wideWidgetModalOpen: false,
            notesTab: "chronicles",
            notesOpen: true,
          });
        }}
        onUpdateStatData={sessionHandlers.onUpdateStatData}
        onSetMessage={sessionHandlers.onSetMessage}
        onCreateMessages={sessionHandlers.onCreateMessages}
        onSendText={sessionHandlers.onSendText}
        onSetInput={sessionHandlers.onSetInput}
        onNotice={sessionHandlers.onNotice}
        onFallbackToGrimoire={sessionHandlers.onFallbackToGrimoire}
        onSessionUpdated={sessionHandlers.onSessionUpdated}
        onWorldbooksUpdated={sessionHandlers.onWorldbooksUpdated}
        onGlobalVarsUpdated={sessionHandlers.onGlobalVarsUpdated}
        onPresetUpdated={sessionHandlers.onPresetUpdated}
        onCardUpdated={sessionHandlers.onCardUpdated}
        onGlobalRegexUpdated={sessionHandlers.onGlobalRegexUpdated}
        onTriggerContinue={sessionHandlers.onTriggerContinue}
      />
    </React.Suspense>
  );
};

const WideStatusModalSlot: React.FC = React.memo(() => {
  const wideWidgetModalOpen = useTheaterOverlayStore((s) => s.wideWidgetModalOpen);
  if (!wideWidgetModalOpen) return null;
  return <WideStatusModalMounted />;
});

interface SelectionPopoverSlotProps {
  snippetSpeaking: boolean;
  onCopyText: (text: string, noticeMsg: string) => Promise<void>;
  onQuoteSelectionToComposer: (text: string) => void;
  onRewriteSelectionWithDirector: (text: string) => void;
  onAppendSelectionToNotes: (text: string) => Promise<void>;
  onAddSelectionToWorldbook: (text: string) => void;
  onSpeakSelectionSnippet: (text: string) => Promise<void>;
}

const SelectionPopoverSlot: React.FC<SelectionPopoverSlotProps> = React.memo((p) => {
  const selectionAnchor = useTheaterOverlayStore((s) => s.selectionAnchor);
  const canUseTts = useTheaterSessionStore(selectCanUseTts);
  return (
    <TheaterSelectionPopover
      anchor={selectionAnchor}
      speaking={p.snippetSpeaking}
      onCopy={(text) => {
        theaterOverlayStore.setSelectionAnchor(null);
        void p.onCopyText(text, "已复制选中文本");
      }}
      onQuoteToComposer={p.onQuoteSelectionToComposer}
      onRewriteWithDirector={p.onRewriteSelectionWithDirector}
      onAppendToNotes={(text) => void p.onAppendSelectionToNotes(text)}
      onAddToWorldbook={p.onAddSelectionToWorldbook}
      onSpeakSnippet={
        !canUseTts ? undefined : (text) => void p.onSpeakSelectionSnippet(text)
      }
    />
  );
});

const ContextMenuSlot: React.FC = React.memo(() => {
  const contextMenu = useTheaterOverlayStore((s) => s.contextMenu);
  return (
    <TheaterContextMenu
      menu={contextMenu}
      onClose={() => theaterOverlayStore.setContextMenu(null)}
    />
  );
});

interface ChapterJumpSlotProps {
  chapterIndexEntries: TheaterChapterIndexEntry[];
  deletingChapter: boolean;
  onJumpToPage: (idx: number) => void;
  onRequestDeleteChapter: (entry: TheaterChapterIndexEntry) => void;
}

const ChapterJumpSlot: React.FC<ChapterJumpSlotProps> = React.memo((p) => {
  const chapterJumpOpen = useTheaterOverlayStore((s) => s.chapterJumpOpen);
  const { activePageIndex, sending, storyNodesCount } = useTheaterSessionStore(
    (s) => ({
      activePageIndex: s.activePageIndex,
      sending: s.sending,
      storyNodesCount: s.storyNodes.length,
    }),
    shallowEqual,
  );
  return (
    <TheaterChapterJumpModal
      open={chapterJumpOpen}
      entries={p.chapterIndexEntries}
      activeIndex={activePageIndex}
      busy={sending || p.deletingChapter}
      canDelete={storyNodesCount > 1}
      onJumpToPage={p.onJumpToPage}
      onRequestDelete={(entry) => {
        theaterOverlayStore.setChapterJumpOpen(false);
        p.onRequestDeleteChapter(entry);
      }}
      onClose={() => theaterOverlayStore.setChapterJumpOpen(false)}
    />
  );
});

const ShortcutsHelpSlot: React.FC = React.memo(() => {
  const shortcutsHelpOpen = useTheaterOverlayStore((s) => s.shortcutsHelpOpen);
  return (
    <TheaterShortcutsHelpModal
      open={shortcutsHelpOpen}
      onClose={() => theaterOverlayStore.setShortcutsHelpOpen(false)}
    />
  );
});

interface OpeningPickerSlotProps {
  classifiedActiveOpenings: ClassifiedOpeningGreeting[];
  currentOpeningGreetingIndex: number;
  switchingGreeting: boolean;
  onSwitchOpeningGreeting: (idx: number) => Promise<void>;
}

const OpeningPickerMounted: React.FC<OpeningPickerSlotProps> = ({
  classifiedActiveOpenings,
  currentOpeningGreetingIndex,
  switchingGreeting,
  onSwitchOpeningGreeting,
}) => {
  const openingPickerState = useTheaterOverlayStore((s) => s.openingPickerState);
  const greetingSelections = useTheaterCatalogStore((s) => s.greetingSelections);
  const { activeCard, sending } = useTheaterSessionStore(
    (s) => ({ activeCard: s.activeCard, sending: s.sending }),
    shallowEqual,
  );
  if (!openingPickerState) return null;

  const catalogHandlers = theaterCatalogStore.getHandlers();
  const pickerCard = openingPickerState.card;
  const pickerOpenings =
    openingPickerState.mode === "switch_current" && pickerCard.id === activeCard?.id
      ? classifiedActiveOpenings
      : classifyCardOpenings(pickerCard);
  const pickerCurrentIndex =
    openingPickerState.mode === "switch_current"
      ? currentOpeningGreetingIndex
      : (greetingSelections[pickerCard.id] ??
        pickRecommendedDefaultGreetingIndex(pickerOpenings));

  return (
    <React.Suspense fallback={null}>
      <TheaterOpeningPickerModal
        open={true}
        cardName={pickerCard.name}
        openings={pickerOpenings}
        currentIndex={pickerCurrentIndex}
        mode={openingPickerState.mode}
        busy={switchingGreeting || sending}
        onSelect={(idx, startImmediately) => {
          if (openingPickerState.mode === "switch_current") {
            if (idx === currentOpeningGreetingIndex) {
              theaterOverlayStore.setOpeningPickerState(null);
              return;
            }
            void onSwitchOpeningGreeting(idx);
          } else {
            catalogHandlers.setGreetingSelections((prev) => ({ ...prev, [pickerCard.id]: idx }));
            theaterOverlayStore.setOpeningPickerState(null);
            if (startImmediately) {
              void catalogHandlers.onCreateSessionForCard(pickerCard.id, idx);
            } else {
              theaterOverlayStore.showNotice(`已为「${pickerCard.name}」选定开场白 #${idx + 1}`);
            }
          }
        }}
        onClose={() => theaterOverlayStore.setOpeningPickerState(null)}
      />
    </React.Suspense>
  );
};

const OpeningPickerSlot: React.FC<OpeningPickerSlotProps> = React.memo((props) => {
  const hasOpeningPicker = useTheaterOverlayStore((s) => Boolean(s.openingPickerState));
  if (!hasOpeningPicker) return null;
  return <OpeningPickerMounted {...props} />;
});

const GalleryMounted: React.FC = () => {
  const activeCard = useTheaterSessionStore((s) => s.activeCard);
  const vis = useTheaterVisualStore(
    (s) => ({
      lightboxOpen: Boolean(s.lightboxState),
      cardGalleryItems: s.cardGalleryItems,
      localGalleryScan: s.localGalleryScan,
      loadingLocalGallery: s.loadingLocalGallery,
      galleryAutoCacheOn: s.galleryAutoCacheOn,
      galleryDownloadProgress: s.galleryDownloadProgress,
    }),
    shallowEqual,
  );
  if (!activeCard) return null;
  const handlers = theaterVisualStore.getHandlers();

  return (
    <React.Suspense fallback={null}>
      <TheaterGalleryModal
        open={true}
        lightboxOpen={vis.lightboxOpen}
        cardName={activeCard.name}
        items={vis.cardGalleryItems}
        localScan={vis.localGalleryScan}
        loadingLocal={vis.loadingLocalGallery}
        autoCacheEnabled={vis.galleryAutoCacheOn}
        downloadProgress={vis.galleryDownloadProgress}
        onToggleAutoCache={(next) => {
          handlers.setGalleryAutoCacheOn(next);
          setGalleryAutoCacheEnabled(next);
          theaterOverlayStore.showNotice(
            next
              ? "已开启「看过即存」：浏览正文时加载成功的外链插图会自动保存到本地图包"
              : "已关闭「看过即存」",
          );
        }}
        onDownloadRemoteUrls={(urls) => handlers.onDownloadGalleryUrls(urls, true)}
        onCancelDownload={() => {
          handlers.galleryDownloadCancelRef.current = true;
        }}
        onBindLocalDir={async (dirPath) => {
          const currentCard = theaterSessionStore.getState().activeCard;
          if (!currentCard) return;
          try {
            const scan = await theaterApi.setCardGalleryDir(currentCard.id, dirPath);
            handlers.setLocalGalleryScan(scan);
            setActiveLocalGalleryFiles(scan);
            theaterOverlayStore.showNotice(
              dirPath
                ? `已绑定本地图包目录（扫描到 ${scan.files.length} 张图片）`
                : `已恢复默认图包目录（${scan.files.length} 张图片）`,
            );
          } catch (err) {
            theaterOverlayStore.showNotice(`绑定图包目录失败：${String(err)}`);
          }
        }}
        onOpenLocalDir={async () => {
          const currentCard = theaterSessionStore.getState().activeCard;
          if (!currentCard) return;
          try {
            const res = await theaterApi.openCardGalleryDir(currentCard.id);
            theaterOverlayStore.showNotice(`已打开图包目录：${res.directory}`);
          } catch (err) {
            theaterOverlayStore.showNotice(`打开目录失败：${String(err)}`);
          }
        }}
        onRefreshLocal={async () => {
          const currentCard = theaterSessionStore.getState().activeCard;
          if (!currentCard) return;
          await handlers.onRefreshLocalGallery(currentCard.id);
          theaterOverlayStore.showNotice("已重新扫描本地图包");
        }}
        onOpenLightbox={(list, idx) => handlers.setLightboxState({ items: list, index: idx })}
        onClose={() => handlers.setGalleryOpen(false)}
      />
    </React.Suspense>
  );
};

const GallerySlot: React.FC = React.memo(() => {
  const galleryOpen = useTheaterVisualStore((s) => s.galleryOpen);
  if (!galleryOpen) return null;
  return <GalleryMounted />;
});

const LightboxMounted: React.FC = () => {
  const lightboxState = useTheaterVisualStore((s) => s.lightboxState);
  const activeCardId = useTheaterSessionStore((s) => s.activeCard?.id);
  if (!lightboxState) return null;
  const handlers = theaterVisualStore.getHandlers();

  return (
    <React.Suspense fallback={null}>
      <TheaterLightboxOverlay
        items={lightboxState.items}
        index={lightboxState.index}
        cardId={activeCardId}
        onChangeIndex={(nextIndex) =>
          handlers.setLightboxState((prev) => (prev ? { ...prev, index: nextIndex } : null))
        }
        onSaveToLocal={async (url) => {
          const currentCard = theaterSessionStore.getState().activeCard;
          if (!currentCard?.id) return;
          try {
            const rep = await theaterApi.downloadCardGalleryImages(currentCard.id, [url]);
            if (rep.scan) {
              handlers.setLocalGalleryScan(rep.scan);
              setActiveLocalGalleryFiles(rep.scan);
              const freshLocal = resolveLocalGalleryOverride(url);
              if (freshLocal) {
                handlers.setLightboxState((prev) =>
                  prev
                    ? {
                        ...prev,
                        items: prev.items.map((it) =>
                          it.rawUrl === url || it.src === url
                            ? { ...it, src: freshLocal, isLocal: true }
                            : it,
                        ),
                      }
                    : null,
                );
              }
            }
            if (rep.downloaded > 0) {
              theaterOverlayStore.showNotice("已将此插图保存到本卡本地图包");
            } else if (rep.skipped > 0) {
              theaterOverlayStore.showNotice("本地图包中已存在同名图片");
            } else {
              theaterOverlayStore.showNotice(
                `保存失败：${rep.failures?.[0]?.reason || "远端图床不可达"}`,
              );
            }
          } catch (err) {
            theaterOverlayStore.showNotice(`保存失败：${String(err)}`);
          }
        }}
        onClose={() => handlers.setLightboxState(null)}
        onNotice={theaterOverlayStore.showNotice}
      />
    </React.Suspense>
  );
};

const LightboxSlot: React.FC = React.memo(() => {
  const hasLightbox = useTheaterVisualStore((s) => Boolean(s.lightboxState));
  if (!hasLightbox) return null;
  return <LightboxMounted />;
});

const PresetTuningMounted: React.FC = () => {
  const {
    activePreset,
    activeCard,
    activeSession,
    activePresetId,
    cards,
    cardPresetPrefs,
    sessions,
  } = useTheaterSessionStore(
    (s) => ({
      activePreset: s.activePreset,
      activeCard: s.activeCard,
      activeSession: s.activeSession,
      activePresetId: s.theaterSnapshot?.activePresetId ?? null,
      cards: s.cards,
      cardPresetPrefs: s.theaterSnapshot?.cardPresetPrefs,
      sessions: s.sessions,
    }),
    shallowEqual,
  );
  const savingPresetTuning = useTheaterOverlayStore((s) => s.savingPresetTuning);
  if (!activePreset) return null;
  const sessionHandlers = theaterSessionStore.getHandlers();

  return (
    <React.Suspense fallback={null}>
      <TheaterPresetTuningDrawer
        open={true}
        preset={activePreset}
        activeCard={activeCard}
        activeSession={activeSession}
        activePresetId={activePresetId}
        cards={cards}
        cardPresetPrefs={cardPresetPrefs}
        sessions={sessions}
        saving={savingPresetTuning}
        onSavePreset={async (nextPreset) => {
          theaterOverlayStore.setSavingPresetTuning(true);
          try {
            const saved = await theaterApi.savePreset(nextPreset);
            sessionHandlers.setTheaterSnapshot((prev) =>
              prev
                ? {
                    ...prev,
                    presets: (prev.presets ?? []).map((pr) =>
                      pr.id === saved.id ? saved : pr,
                    ),
                  }
                : prev,
            );
          } catch (err) {
            theaterOverlayStore.showNotice(`保存预设调整失败：${String(err)}`);
          } finally {
            theaterOverlayStore.setSavingPresetTuning(false);
          }
        }}
        onOpenFullCodex={() => {
          theaterOverlayStore.setState({
            presetTuningOpen: false,
            codexInitialSection: "presets",
            codexInitialPresetSubTab: "basic",
            codexOpen: true,
          });
        }}
        onClose={() => theaterOverlayStore.setPresetTuningOpen(false)}
      />
    </React.Suspense>
  );
};

const PresetTuningSlot: React.FC = React.memo(() => {
  const presetTuningOpen = useTheaterOverlayStore((s) => s.presetTuningOpen);
  if (!presetTuningOpen) return null;
  return <PresetTuningMounted />;
});

interface SyncModalSlotProps {
  onSyncCompleted: () => void;
}

const SyncModalSlot: React.FC<SyncModalSlotProps> = React.memo(({ onSyncCompleted }) => {
  const { syncOpen, syncAutoStartScanner } = useTheaterOverlayStore(
    (s) => ({
      syncOpen: s.syncOpen,
      syncAutoStartScanner: s.syncAutoStartScanner,
    }),
    shallowEqual,
  );
  const { isMobileRuntime, pcPeerStatus, pcRemoteTtsReady } = useTheaterSessionStore(
    (s) => ({
      isMobileRuntime: s.isMobileRuntime,
      pcPeerStatus: s.pcPeerStatus,
      pcRemoteTtsReady: s.pcRemoteTtsReady,
    }),
    shallowEqual,
  );
  if (!syncOpen) return null;
  return (
    <React.Suspense fallback={null}>
      <TheaterSyncModal
        open={true}
        isMobileRuntime={isMobileRuntime}
        autoStartScanner={syncAutoStartScanner}
        pcPeerStatus={pcPeerStatus}
        pcRemoteTtsReady={pcRemoteTtsReady}
        onClose={() => {
          theaterOverlayStore.setSyncAutoStartScanner(false);
          theaterOverlayStore.setSyncOpen(false);
        }}
        onSyncCompleted={onSyncCompleted}
        onShowNotice={theaterOverlayStore.showNotice}
      />
    </React.Suspense>
  );
});

const CgOverlaySlot: React.FC = React.memo(() => {
  const cgOverlayPath = useTheaterVisualStore((s) => s.cgOverlayPath);
  if (!cgOverlayPath) return null;
  const handlers = theaterVisualStore.getHandlers();

  return (
    <div
      onClick={() => {
        theaterFoley.playClick("soft");
        handlers.setCgOverlayPath(null);
      }}
      className="fixed inset-0 z-[92] bg-[#17131C]/92 flex flex-col items-center justify-center p-8 cursor-pointer"
    >
      <img
        src={convertFileSrc(cgOverlayPath)}
        alt="Event CG"
        className="max-w-full max-h-[82vh] rounded-2xl shadow-2xl border-2 border-[#C5A265]/65"
      />
      <span className="mt-3 text-xs text-[#E6CA8E]">点击任意处返回《妮可冒险谭》</span>
    </div>
  );
});

/**
 * Lazy-loaded drawers, modals, context menus, selection popovers, gallery/lightbox,
 * and full-screen CG overlay for `TheaterWindow`.
 * Each overlay slot subscribes independently to its own domain-scoped external store.
 */
export const TheaterStageOverlays: React.FC<TheaterStageOverlaysProps> = (p) => {
  return (
    <>
      <CatalogDrawerSlot />
      <BranchTreeSlot
        deletingChapter={p.deletingChapter}
        onBranchTreeSelect={p.onBranchTreeSelect}
        onBranchTreeDelete={p.onBranchTreeDelete}
        onForkNode={p.onForkNode}
      />
      <ConsciousnessDrawerSlot />
      <NotesDrawerSlot currentOpeningGreetingIndex={p.currentOpeningGreetingIndex} />
      <WorkshopSlot workshopDirtyRef={p.workshopDirtyRef} />
      <CodexSlot />
      <CgStudioSlot />
      <WideStatusModalSlot />
      <SelectionPopoverSlot
        snippetSpeaking={p.snippetSpeaking}
        onCopyText={p.onCopyText}
        onQuoteSelectionToComposer={p.onQuoteSelectionToComposer}
        onRewriteSelectionWithDirector={p.onRewriteSelectionWithDirector}
        onAppendSelectionToNotes={p.onAppendSelectionToNotes}
        onAddSelectionToWorldbook={p.onAddSelectionToWorldbook}
        onSpeakSelectionSnippet={p.onSpeakSelectionSnippet}
      />
      <ContextMenuSlot />
      <ChapterJumpSlot
        chapterIndexEntries={p.chapterIndexEntries}
        deletingChapter={p.deletingChapter}
        onJumpToPage={p.onJumpToPage}
        onRequestDeleteChapter={p.onRequestDeleteChapter}
      />
      <TheaterDeleteChapterModal
        target={p.pendingDeleteChapter}
        busy={p.deletingChapter}
        onConfirm={(nodeId, mode) => void p.onDeleteTreeNode(nodeId, mode)}
        onCancel={() => p.setPendingDeleteChapter(null)}
      />
      <ShortcutsHelpSlot />
      <OpeningPickerSlot
        classifiedActiveOpenings={p.classifiedActiveOpenings}
        currentOpeningGreetingIndex={p.currentOpeningGreetingIndex}
        switchingGreeting={p.switchingGreeting}
        onSwitchOpeningGreeting={p.onSwitchOpeningGreeting}
      />
      <GallerySlot />
      <LightboxSlot />
      <PresetTuningSlot />
      <SyncModalSlot onSyncCompleted={p.onSyncCompleted} />
      <CgOverlaySlot />
    </>
  );
};
