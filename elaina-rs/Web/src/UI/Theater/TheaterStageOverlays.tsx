import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  resolveCardExpressionSprite,
  theaterApi,
  type TheaterCardGalleryScan,
  type TheaterCharacterCard,
  type TheaterCompactionSettings,
  type TheaterDrawingConfig,
  type TheaterGenerateCgOptions,
  type TheaterMemoryTable,
  type TheaterMemoryTableUpdateMode,
  type TheaterPersonaAnalyzerConfig,
  type TheaterPersonaDossierGroup,
  type TheaterPreset,
  type TheaterRegexScript,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStateSnapshot,
  type TheaterStoryNode,
  type TheaterTurn,
  type TheaterWeatherKind,
  type TheaterWorldbook,
} from "../../Service/theaterApi";
import type { CodexSection, TheaterCodexWorldbookJump } from "./TheaterCodexView";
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
  type CardGalleryItem,
} from "./cardGallery";
import type { TheaterGalleryDownloadProgress } from "./overlays/TheaterGalleryModal";
import type { TheaterStatusBlock } from "./theaterRichText";
import type {
  ExtractedCardHtmlWidget,
  TheaterHtmlWidgetSeedContext,
} from "./TheaterHtmlWidget";
import {
  TheaterChapterJumpModal,
  TheaterContextMenu,
  TheaterDeleteChapterModal,
  TheaterSelectionPopover,
  TheaterShortcutsHelpModal,
  type TheaterChapterIndexEntry,
  type TheaterContextMenuState,
  type TheaterPendingDeleteChapter,
  type TheaterSelectionAnchor,
} from "./TheaterInteractionOverlays";
import { formatRelativeTimeShort, toRomanNumeral } from "./theaterReadingHelpers";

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

type CatalogDrawerProps = React.ComponentProps<typeof TheaterCatalogDrawer>;
type NotesDrawerProps = React.ComponentProps<typeof TheaterNotesDrawer>;
type CgStudioProps = React.ComponentProps<typeof TheaterCgStudioModal>;

export interface TheaterStageOverlaysProps {
  // Core domain state
  theaterSnapshot: TheaterStateSnapshot | null;
  setTheaterSnapshot: React.Dispatch<React.SetStateAction<TheaterStateSnapshot | null>>;
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  activeSession: TheaterSession | null;
  setActiveSession: React.Dispatch<React.SetStateAction<TheaterSession | null>>;
  activeCard: TheaterCharacterCard | null;
  activePreset: TheaterPreset | null;
  displayedStageTurn: TheaterTurn | null;
  currentStoryNode: TheaterStoryNode | null;
  storyNodes: TheaterStoryNode[];
  totalPages: number;
  activePageIndex: number;
  displayedPageNumber: number;
  sending: boolean;
  effectiveProvider: string;
  effectiveModel: string;
  availableModelGroups: Array<{ provider: string; models: string[] }>;
  effectiveRenderPipeline: "grimoire" | "tavern_compat";
  // Catalog drawer
  drawerOpen: boolean;
  setDrawerOpen: React.Dispatch<React.SetStateAction<boolean>>;
  fileInputRef: React.RefObject<HTMLInputElement | null>;
  drawerSearch: string;
  setDrawerSearch: React.Dispatch<React.SetStateAction<string>>;
  bookcaseData: CatalogDrawerProps["bookcaseData"];
  expandedCardIds: Record<string, boolean>;
  setExpandedCardIds: React.Dispatch<React.SetStateAction<Record<string, boolean>>>;
  greetingSelections: Record<string, number>;
  setGreetingSelections: React.Dispatch<React.SetStateAction<Record<string, number>>>;
  editingVoiceCardId: string | null;
  setEditingVoiceCardId: React.Dispatch<React.SetStateAction<string | null>>;
  voiceDraftMode: "default" | "gpt-sovits-v5turbo";
  setVoiceDraftMode: React.Dispatch<React.SetStateAction<"default" | "gpt-sovits-v5turbo">>;
  voiceDraftModel: string;
  setVoiceDraftModel: React.Dispatch<React.SetStateAction<string>>;
  voiceDraftLang: string;
  setVoiceDraftLang: React.Dispatch<React.SetStateAction<string>>;
  voiceDraftRefAudio: string;
  setVoiceDraftRefAudio: React.Dispatch<React.SetStateAction<string>>;
  confirmDeleteSessionId: string | null;
  setConfirmDeleteSessionId: React.Dispatch<React.SetStateAction<string | null>>;
  renamingSessionId: string | null;
  setRenamingSessionId: React.Dispatch<React.SetStateAction<string | null>>;
  renameSessionDraft: string;
  setRenameSessionDraft: React.Dispatch<React.SetStateAction<string>>;
  confirmDeleteCardId: string | null;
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
  // Branch tree
  backlogOpen: boolean;
  setBacklogOpen: React.Dispatch<React.SetStateAction<boolean>>;
  onBranchTreeSelect: (nodeId: string, previewOnly: boolean) => void;
  onBranchTreeDelete: (nodeId: string) => void;
  onForkNode?: (nodeId: string) => void | Promise<void>;
  // Consciousness & Notes drawers
  consciousnessOpen: boolean;
  setConsciousnessOpen: React.Dispatch<React.SetStateAction<boolean>>;
  notesOpen: boolean;
  setNotesOpen: React.Dispatch<React.SetStateAction<boolean>>;
  notesTab: "persona" | "chronicles" | "tables";
  setNotesTab: React.Dispatch<React.SetStateAction<"persona" | "chronicles" | "tables">>;
  branchChronicleStats: NotesDrawerProps["branchChronicleStats"];
  compactionDraft: TheaterCompactionSettings;
  setCompactionDraft: React.Dispatch<React.SetStateAction<TheaterCompactionSettings>>;
  archivingBatch: boolean;
  consolidatingChronicles: boolean;
  editingChronicleId: string | null;
  setEditingChronicleId: React.Dispatch<React.SetStateAction<string | null>>;
  editingChronicleTitle: string;
  setEditingChronicleTitle: React.Dispatch<React.SetStateAction<string>>;
  editingChronicleContent: string;
  setEditingChronicleContent: React.Dispatch<React.SetStateAction<string>>;
  savingMemoryTables: boolean;
  refreshingMemoryTables: boolean;
  savingNotes: boolean;
  summarizingSession: boolean;
  notePersonaDraft: string;
  setNotePersonaDraft: React.Dispatch<React.SetStateAction<string>>;
  noteUserNameOverrideDraft: string;
  setNoteUserNameOverrideDraft: React.Dispatch<React.SetStateAction<string>>;
  noteDepthDraft: number;
  setNoteDepthDraft: React.Dispatch<React.SetStateAction<number>>;
  noteRoleDraft: "system" | "user" | "assistant";
  setNoteRoleDraft: React.Dispatch<React.SetStateAction<"system" | "user" | "assistant">>;
  noteAuthorDraft: string;
  setNoteAuthorDraft: React.Dispatch<React.SetStateAction<string>>;
  noteSummaryDraft: string;
  setNoteSummaryDraft: React.Dispatch<React.SetStateAction<string>>;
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
  onToggleChronicleHide: (entry: import("../../Service/theaterApi").TheaterChronicleEntry) => Promise<void>;
  onSaveChronicleEdit: () => Promise<void>;
  onPromoteChronicle: (entry: import("../../Service/theaterApi").TheaterChronicleEntry) => Promise<void>;
  onDeleteChronicle: (entry: import("../../Service/theaterApi").TheaterChronicleEntry) => Promise<void>;
  onSummarizeCurrentSession: () => Promise<void>;
  onSaveStoryNotes: () => Promise<void>;
  personaAnalyzerRunning: boolean;
  personaAnalyzerSaving: boolean;
  onUpdatePersonaAnalyzer: (payload: {
    enabled?: boolean;
    config?: TheaterPersonaAnalyzerConfig;
    initDefault?: boolean;
    templateId?: string;
    importRubyJson?: string;
  }) => Promise<void>;
  onRunPersonaAnalyzer: (taskId?: string) => Promise<void>;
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
  availableGuestCards?: TheaterCharacterCard[];
  guestCardIds?: string[];
  speakerVoiceMap?: Record<string, string>;
  onUpdateSessionCast?: (payload: {
    guestCardIds?: string[];
    speakerVoiceMap?: Record<string, string>;
  }) => void | Promise<void>;
  // Workshop & Codex
  workshopOpen: boolean;
  setWorkshopOpen: React.Dispatch<React.SetStateAction<boolean>>;
  workshopDirtyRef: React.MutableRefObject<boolean>;
  setStreamingTurn: React.Dispatch<React.SetStateAction<TheaterTurn | null>>;
  setLiveAtmosphere: React.Dispatch<
    React.SetStateAction<{
      lighting?: string | null;
      bgmMood?: string | null;
      weather?: TheaterWeatherKind;
    } | null>
  >;
  setViewingPageIndex: React.Dispatch<React.SetStateAction<number | null>>;
  setBeatIndex: React.Dispatch<React.SetStateAction<number>>;
  triggerPageFlip: (mode: "chapter" | "chapter-back" | "leaf", playSound: boolean) => void;
  codexOpen: boolean;
  setCodexOpen: React.Dispatch<React.SetStateAction<boolean>>;
  codexInitialSection: CodexSection;
  setCodexInitialSection: React.Dispatch<React.SetStateAction<CodexSection>>;
  codexInitialPresetSubTab: "basic" | "tuning" | "spreset" | undefined;
  setCodexInitialPresetSubTab: React.Dispatch<
    React.SetStateAction<"basic" | "tuning" | "spreset" | undefined>
  >;
  codexInitialWorldbookSeed: { id: number; name: string; content: string } | null;
  setCodexInitialWorldbookSeed: React.Dispatch<
    React.SetStateAction<{ id: number; name: string; content: string } | null>
  >;
  codexInitialWorldbookJump?: TheaterCodexWorldbookJump | null;
  setCodexInitialWorldbookJump?: React.Dispatch<
    React.SetStateAction<TheaterCodexWorldbookJump | null>
  >;
  codexInitialModelTarget: { provider: string; model: string } | null;
  setCodexInitialModelTarget: React.Dispatch<
    React.SetStateAction<{ provider: string; model: string } | null>
  >;
  // CG Studio & Wide Status Modal
  cgStudioOpen: boolean;
  setCgStudioOpen: React.Dispatch<React.SetStateAction<boolean>>;
  drawingDraft: TheaterDrawingConfig;
  setDrawingDraft: React.Dispatch<React.SetStateAction<TheaterDrawingConfig>>;
  compatibleDrawingProviders: CgStudioProps["compatibleDrawingProviders"];
  globalImagePrimary?: CgStudioProps["globalImagePrimary"];
  cgPromptDraft: string;
  setCgPromptDraft: React.Dispatch<React.SetStateAction<string>>;
  cgPromptUsedLlm: boolean;
  cgPromptWarning?: string | null;
  cgDraftingPrompt: boolean;
  cgGenerating: boolean;
  savingDrawingCfg: boolean;
  extractingVisualDna?: boolean;
  inlinePlanning?: boolean;
  inlineRenderingAll?: boolean;
  inlineIllustrationCount?: number;
  inlinePendingCount?: number;
  onDraftCgPrompt: (
    explicitTurnId?: string,
    overrides?: {
      promptTemplate?: string;
      stylePrefix?: string;
      customDistillPrompt?: string;
    },
  ) => Promise<void>;
  onSaveDrawingConfig: (silent?: boolean) => Promise<void>;
  onExtractVisualDna?: () => Promise<void>;
  onGenerateCg: (opts?: TheaterGenerateCgOptions) => Promise<void>;
  onPlanInlineIllustrations?: (opts?: {
    presetId?: string;
    imageCount?: number;
    userRequirement?: string;
  }) => Promise<void>;
  onRenderAllInlineIllustrations?: () => Promise<void>;
  wideWidgetModalOpen: boolean;
  setWideWidgetModalOpen: React.Dispatch<React.SetStateAction<boolean>>;
  hasStatusDossierContent: boolean;
  leftDossierView: "grimoire" | "card_html";
  setLeftDossierView: React.Dispatch<React.SetStateAction<"grimoire" | "card_html">>;
  totalFrontispieceStatusFields: number;
  frontispieceStatusBlocks: TheaterStatusBlock[];
  statusWidgets: ExtractedCardHtmlWidget[];
  widgetSeedContext: TheaterHtmlWidgetSeedContext;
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
  onTriggerContinue: () => void;
  // Interaction overlays
  selectionAnchor: TheaterSelectionAnchor | null;
  setSelectionAnchor: React.Dispatch<React.SetStateAction<TheaterSelectionAnchor | null>>;
  snippetSpeaking: boolean;
  onCopyText: (text: string, noticeMsg: string) => Promise<void>;
  onQuoteSelectionToComposer: (text: string) => void;
  onRewriteSelectionWithDirector: (text: string) => void;
  onAppendSelectionToNotes: (text: string) => Promise<void>;
  onAddSelectionToWorldbook: (text: string) => void;
  onSpeakSelectionSnippet: (text: string) => Promise<void>;
  contextMenu: TheaterContextMenuState | null;
  setContextMenu: React.Dispatch<React.SetStateAction<TheaterContextMenuState | null>>;
  chapterJumpOpen: boolean;
  setChapterJumpOpen: React.Dispatch<React.SetStateAction<boolean>>;
  chapterIndexEntries: TheaterChapterIndexEntry[];
  deletingChapter: boolean;
  onJumpToPage: (idx: number) => void;
  onRequestDeleteChapter: (entry: TheaterChapterIndexEntry) => void;
  pendingDeleteChapter: TheaterPendingDeleteChapter | null;
  setPendingDeleteChapter: React.Dispatch<React.SetStateAction<TheaterPendingDeleteChapter | null>>;
  onDeleteTreeNode: (nodeId: string, mode?: "single" | "prune") => Promise<void>;
  shortcutsHelpOpen: boolean;
  setShortcutsHelpOpen: React.Dispatch<React.SetStateAction<boolean>>;
  // Opening picker, gallery, lightbox, preset tuning, CG overlay
  openingPickerState: { card: TheaterCharacterCard; mode: "switch_current" | "pick_for_new" } | null;
  setOpeningPickerState: React.Dispatch<
    React.SetStateAction<{
      card: TheaterCharacterCard;
      mode: "switch_current" | "pick_for_new";
    } | null>
  >;
  classifiedActiveOpenings: ClassifiedOpeningGreeting[];
  currentOpeningGreetingIndex: number;
  switchingGreeting: boolean;
  onSwitchOpeningGreeting: (idx: number) => Promise<void>;
  galleryOpen: boolean;
  setGalleryOpen: React.Dispatch<React.SetStateAction<boolean>>;
  cardGalleryItems: CardGalleryItem[];
  localGalleryScan: TheaterCardGalleryScan | null;
  setLocalGalleryScan: React.Dispatch<React.SetStateAction<TheaterCardGalleryScan | null>>;
  loadingLocalGallery: boolean;
  galleryAutoCacheOn: boolean;
  setGalleryAutoCacheOn: React.Dispatch<React.SetStateAction<boolean>>;
  galleryDownloadProgress: TheaterGalleryDownloadProgress | null;
  galleryDownloadCancelRef: React.MutableRefObject<boolean>;
  onDownloadGalleryUrls: (urls: string[], showToast?: boolean) => Promise<void>;
  onRefreshLocalGallery: (cardId?: string | null) => Promise<void>;
  lightboxState: { items: CardGalleryItem[]; index: number } | null;
  setLightboxState: React.Dispatch<
    React.SetStateAction<{ items: CardGalleryItem[]; index: number } | null>
  >;
  presetTuningOpen: boolean;
  setPresetTuningOpen: React.Dispatch<React.SetStateAction<boolean>>;
  savingPresetTuning: boolean;
  setSavingPresetTuning: React.Dispatch<React.SetStateAction<boolean>>;
  syncOpen: boolean;
  setSyncOpen: React.Dispatch<React.SetStateAction<boolean>>;
  isMobileRuntime: boolean;
  onSyncCompleted: () => void;
  cgOverlayPath: string | null;
  setCgOverlayPath: React.Dispatch<React.SetStateAction<string | null>>;
  onOpenStatusDockFromNotes: () => void;
  showNotice: (msg: string) => void;
}

/**
 * Lazy-loaded drawers, modals, context menus, selection popovers, gallery/lightbox,
 * and full-screen CG overlay for `TheaterWindow`.
 */
export const TheaterStageOverlays: React.FC<TheaterStageOverlaysProps> = (p) => {
  return (
    <>
      {/* Unified Character-Card & Chapters Bookcase Drawer (Lazy-loaded) */}
      {p.drawerOpen && (
        <React.Suspense fallback={null}>
          <TheaterCatalogDrawer
            cards={p.cards}
            sessions={p.sessions}
            activeSession={p.activeSession}
            activeCard={p.activeCard}
            theaterSnapshot={p.theaterSnapshot}
            fileInputRef={p.fileInputRef}
            drawerSearch={p.drawerSearch}
            setDrawerSearch={p.setDrawerSearch}
            bookcaseData={p.bookcaseData}
            expandedCardIds={p.expandedCardIds}
            setExpandedCardIds={p.setExpandedCardIds}
            greetingSelections={p.greetingSelections}
            setGreetingSelections={p.setGreetingSelections}
            editingVoiceCardId={p.editingVoiceCardId}
            setEditingVoiceCardId={p.setEditingVoiceCardId}
            voiceDraftMode={p.voiceDraftMode}
            setVoiceDraftMode={p.setVoiceDraftMode}
            voiceDraftModel={p.voiceDraftModel}
            setVoiceDraftModel={p.setVoiceDraftModel}
            voiceDraftLang={p.voiceDraftLang}
            setVoiceDraftLang={p.setVoiceDraftLang}
            voiceDraftRefAudio={p.voiceDraftRefAudio}
            setVoiceDraftRefAudio={p.setVoiceDraftRefAudio}
            confirmDeleteSessionId={p.confirmDeleteSessionId}
            setConfirmDeleteSessionId={p.setConfirmDeleteSessionId}
            renamingSessionId={p.renamingSessionId}
            setRenamingSessionId={p.setRenamingSessionId}
            renameSessionDraft={p.renameSessionDraft}
            setRenameSessionDraft={p.setRenameSessionDraft}
            confirmDeleteCardId={p.confirmDeleteCardId}
            setConfirmDeleteCardId={p.setConfirmDeleteCardId}
            resolveCardThumbPath={(card) => resolveCardExpressionSprite(card, "gentle")}
            formatRelativeTimeShort={formatRelativeTimeShort}
            onClose={() => p.setDrawerOpen(false)}
            onImportFiles={p.onImportFiles}
            onToggleMemoryScope={p.onToggleMemoryScope}
            onToggleFlowback={p.onToggleFlowback}
            onSessionUpdated={p.setActiveSession}
            onRefreshCatalog={p.onRefreshCatalog}
            onSelectSession={p.onSelectSession}
            onCreateSessionForCard={p.onCreateSessionForCard}
            onEnsureFullCard={p.onEnsureFullCard}
            onOpenOpeningPicker={(card) => {
              if (card.isSummary && p.onEnsureFullCard) {
                void p.onEnsureFullCard(card.id).then((full) => {
                  p.setOpeningPickerState({ card: full ?? card, mode: "pick_for_new" });
                });
              } else {
                p.setOpeningPickerState({ card, mode: "pick_for_new" });
              }
            }}
            onRenameSession={p.onRenameSession}
            onDeleteSession={p.onDeleteSession}
            onDeleteCard={p.onDeleteCard}
            onSaveCardVoice={p.onSaveCardVoice}
            onImportJsonlForCard={p.onImportJsonlForCard}
            onExportSessionJsonl={p.onExportSessionJsonl}
            onExportSessionLightNovel={p.onExportSessionLightNovel}
            onShowNotice={p.showNotice}
          />
        </React.Suspense>
      )}

      {/* Visual Story Branch Tree Drawer (Sunlit Parchment Grimoire) */}
      {p.backlogOpen && p.activeSession && (
        <div
          onClick={() => {
            theaterFoley.playDrawerRustle();
            p.setBacklogOpen(false);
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
                <span className="text-[11px] text-[#8E6F42]">共 {p.storyNodes.length} 个节点</span>
              </div>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playDrawerRustle();
                  p.setBacklogOpen(false);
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
                nodes={p.storyNodes}
                activeLeafId={p.activeSession.activeLeafId}
                currentPageNodeId={p.currentStoryNode?.id}
                busy={p.sending || p.deletingChapter}
                onSelectNode={p.onBranchTreeSelect}
                onDeleteNode={p.onBranchTreeDelete}
                onForkNode={p.onForkNode}
              />
            </React.Suspense>
          </aside>
        </div>
      )}

      {/* Standalone Consciousness Engine Drawer (`意识`, Lazy-loaded) */}
      {p.consciousnessOpen && p.activeSession && (
        <React.Suspense fallback={null}>
          <TheaterConsciousnessDrawer
            activeSession={p.activeSession}
            availableModelGroups={p.availableModelGroups}
            running={p.personaAnalyzerRunning}
            saving={p.personaAnalyzerSaving}
            onClose={() => p.setConsciousnessOpen(false)}
            onUpdateAnalyzer={p.onUpdatePersonaAnalyzer}
            onRunAnalyzer={p.onRunPersonaAnalyzer}
            onUpdateDossierEntry={p.onUpdatePersonaDossierEntry}
            onShowNotice={p.showNotice}
          />
        </React.Suspense>
      )}

      {/* Story Notes & Long-Term Compaction Slide-Over (Lazy-loaded) */}
      {p.notesOpen && p.activeSession && (
        <React.Suspense fallback={null}>
          <TheaterNotesDrawer
            activeSession={p.activeSession}
            theaterSnapshot={p.theaterSnapshot}
            notesTab={p.notesTab}
            setNotesTab={p.setNotesTab}
            totalPages={p.totalPages}
            sending={p.sending}
            effectiveModel={p.effectiveModel}
            availableModelGroups={p.availableModelGroups}
            branchChronicleStats={p.branchChronicleStats}
            compactionDraft={p.compactionDraft}
            setCompactionDraft={p.setCompactionDraft}
            archivingBatch={p.archivingBatch}
            consolidatingChronicles={p.consolidatingChronicles}
            editingChronicleId={p.editingChronicleId}
            setEditingChronicleId={p.setEditingChronicleId}
            editingChronicleTitle={p.editingChronicleTitle}
            setEditingChronicleTitle={p.setEditingChronicleTitle}
            editingChronicleContent={p.editingChronicleContent}
            setEditingChronicleContent={p.setEditingChronicleContent}
            savingMemoryTables={p.savingMemoryTables}
            refreshingMemoryTables={p.refreshingMemoryTables}
            savingNotes={p.savingNotes}
            summarizingSession={p.summarizingSession}
            notePersonaDraft={p.notePersonaDraft}
            setNotePersonaDraft={p.setNotePersonaDraft}
            noteUserNameOverrideDraft={p.noteUserNameOverrideDraft}
            setNoteUserNameOverrideDraft={p.setNoteUserNameOverrideDraft}
            noteDepthDraft={p.noteDepthDraft}
            setNoteDepthDraft={p.setNoteDepthDraft}
            noteRoleDraft={p.noteRoleDraft}
            setNoteRoleDraft={p.setNoteRoleDraft}
            noteAuthorDraft={p.noteAuthorDraft}
            setNoteAuthorDraft={p.setNoteAuthorDraft}
            noteSummaryDraft={p.noteSummaryDraft}
            setNoteSummaryDraft={p.setNoteSummaryDraft}
            onClose={() => p.setNotesOpen(false)}
            onOpenCodexSection={(sec) => {
              p.setNotesOpen(false);
              p.setCodexInitialSection(sec);
              p.setCodexOpen(true);
            }}
            onUpdateMemoryTables={p.onUpdateMemoryTables}
            onRefreshMemoryTables={p.onRefreshMemoryTables}
            onArchiveBatch={p.onArchiveBatch}
            onConsolidateChronicles={p.onConsolidateChronicles}
            onToggleChronicleHide={p.onToggleChronicleHide}
            onSaveChronicleEdit={p.onSaveChronicleEdit}
            onPromoteChronicle={p.onPromoteChronicle}
            onDeleteChronicle={p.onDeleteChronicle}
            onSummarizeCurrentSession={p.onSummarizeCurrentSession}
            onSaveStoryNotes={p.onSaveStoryNotes}
            hasCardStatusBar={p.hasStatusDossierContent}
            onOpenStatusDock={p.onOpenStatusDockFromNotes}
            availableGuestCards={p.availableGuestCards}
            guestCardIds={p.guestCardIds}
            speakerVoiceMap={p.speakerVoiceMap}
            onUpdateSessionCast={p.onUpdateSessionCast}
            onShowNotice={p.showNotice}
          />
        </React.Suspense>
      )}

      {/* Integrated Character Card Authoring Workbench (`写卡工坊`, desktop only) */}
      {p.workshopOpen && !p.isMobileRuntime && (
        <div className="theater-mobile-fullscreen-overlay absolute inset-0 z-40 shadow-[0_14px_40px_rgba(68,50,30,0.24)]">
          <React.Suspense
            fallback={
              <div className="parchment-page theater-subpanel flex h-full w-full items-center justify-center rounded-2xl border border-[#C5A265]/45 text-xs text-[#7D6E5F]">
                正在打开写卡工坊…
              </div>
            }
          >
            <TheaterCardWorkshop
              cards={p.cards}
              initialCardId={p.activeCard?.id ?? null}
              effectiveProvider={p.effectiveProvider}
              effectiveModel={p.effectiveModel}
              onRefreshState={p.onRefreshCatalog}
              onEnsureFullCard={p.onEnsureFullCard}
              onHotPlaytest={async (card) => {
                const ok = await p.onHotPlaytestCard(card);
                if (ok) {
                  p.setWorkshopOpen(false);
                  p.workshopDirtyRef.current = false;
                }
              }}
              onDirtyChange={(isDirty) => {
                p.workshopDirtyRef.current = isDirty;
              }}
              onClose={() => {
                p.workshopDirtyRef.current = false;
                p.setWorkshopOpen(false);
              }}
            />
          </React.Suspense>
        </div>
      )}

      {/* Sunlit Parchment Codex Overlay (`藏书阁`: Presets / Worldbooks / Regex / Prompt Inspector) */}
      {p.codexOpen && (
        <div className="theater-mobile-fullscreen-overlay absolute inset-0 z-40 shadow-[0_14px_40px_rgba(68,50,30,0.24)]">
          <React.Suspense
            fallback={
              <div className="parchment-page theater-subpanel flex h-full w-full items-center justify-center rounded-2xl border border-[#C5A265]/45 text-xs text-[#7D6E5F]">
                正在打开藏书阁…
              </div>
            }
          >
            <TheaterCodexView
              snapshot={p.theaterSnapshot}
              activeSession={p.activeSession}
              activeCard={p.activeCard}
              initialSection={p.codexInitialSection}
              initialPresetSubTab={p.codexInitialPresetSubTab}
              initialWorldbookSeed={p.codexInitialWorldbookSeed}
              initialWorldbookJump={p.codexInitialWorldbookJump}
              initialModelTarget={p.codexInitialModelTarget}
              onRefreshState={p.onRefreshCatalog}
              onSessionUpdated={(updated) => p.setActiveSession(updated)}
              onClose={() => {
                theaterFoley.playDrawerRustle();
                p.setCodexOpen(false);
                p.setCodexInitialPresetSubTab(undefined);
                p.setCodexInitialWorldbookSeed(null);
                p.setCodexInitialWorldbookJump?.(null);
                p.setCodexInitialModelTarget(null);
              }}
            />
          </React.Suspense>
        </div>
      )}

      {/* Sunlit Parchment Illustration Studio Modal (Lazy-loaded) */}
      {p.cgStudioOpen && (
        <React.Suspense fallback={null}>
          <TheaterCgStudioModal
            displayedPageRoman={toRomanNumeral(p.displayedPageNumber)}
            hasExistingCg={Boolean(p.displayedStageTurn?.cgPath)}
            drawingDraft={p.drawingDraft}
            setDrawingDraft={p.setDrawingDraft}
            compatibleDrawingProviders={p.compatibleDrawingProviders}
            availableChatModelGroups={p.availableModelGroups}
            summaryModelHint={
              p.activeSession?.compaction?.summaryProvider &&
              p.activeSession?.compaction?.summaryModel
                ? `${p.activeSession.compaction.summaryProvider} / ${p.activeSession.compaction.summaryModel}`
                : null
            }
            globalImagePrimary={p.globalImagePrimary}
            cgPromptDraft={p.cgPromptDraft}
            setCgPromptDraft={p.setCgPromptDraft}
            cgPromptUsedLlm={p.cgPromptUsedLlm}
            cgPromptWarning={p.cgPromptWarning}
            cgDraftingPrompt={p.cgDraftingPrompt}
            cgGenerating={p.cgGenerating}
            savingDrawingCfg={p.savingDrawingCfg}
            extractingVisualDna={p.extractingVisualDna}
            inlinePlanning={p.inlinePlanning}
            inlineRenderingAll={p.inlineRenderingAll}
            inlineIllustrationCount={p.inlineIllustrationCount}
            inlinePendingCount={p.inlinePendingCount}
            onDraftPrompt={p.onDraftCgPrompt}
            onSaveConfig={p.onSaveDrawingConfig}
            onExtractVisualDna={p.onExtractVisualDna}
            onGenerateCg={p.onGenerateCg}
            onPlanInlineIllustrations={p.onPlanInlineIllustrations}
            onRenderAllInlineIllustrations={p.onRenderAllInlineIllustrations}
            onClose={() => p.setCgStudioOpen(false)}
          />
        </React.Suspense>
      )}

      {/* Wide Status Dossier Modal (Lazy-loaded) */}
      {p.wideWidgetModalOpen && p.hasStatusDossierContent && (
        <React.Suspense fallback={null}>
          <TheaterWideStatusModal
            sessionId={p.activeSession?.id ?? null}
            turnId={p.displayedStageTurn?.id ?? "init"}
            cardName={p.activeCard?.name ?? "本幕"}
            effectiveRenderPipeline={p.effectiveRenderPipeline}
            leftDossierView={p.leftDossierView}
            setLeftDossierView={p.setLeftDossierView}
            totalFields={p.totalFrontispieceStatusFields}
            frontispieceStatusBlocks={p.frontispieceStatusBlocks}
            statusWidgets={p.statusWidgets}
            widgetSeedContext={p.widgetSeedContext}
            onClose={() => p.setWideWidgetModalOpen(false)}
            onOpenCompactionSettings={() => {
              p.setWideWidgetModalOpen(false);
              p.setNotesTab("chronicles");
              p.setNotesOpen(true);
            }}
            onUpdateStatData={p.onUpdateStatData}
            onSetMessage={p.onSetMessage}
            onCreateMessages={p.onCreateMessages}
            onSendText={p.onSendText}
            onSetInput={p.onSetInput}
            onNotice={p.onNotice}
            onFallbackToGrimoire={p.onFallbackToGrimoire}
            onSessionUpdated={p.onSessionUpdated}
            onWorldbooksUpdated={p.onWorldbooksUpdated}
            onGlobalVarsUpdated={p.onGlobalVarsUpdated}
            onPresetUpdated={p.onPresetUpdated}
            onCardUpdated={p.onCardUpdated}
            onGlobalRegexUpdated={p.onGlobalRegexUpdated}
            onTriggerContinue={p.onTriggerContinue}
          />
        </React.Suspense>
      )}

      {/* Floating Sunlit-Parchment Text Selection Popover */}
      <TheaterSelectionPopover
        anchor={p.selectionAnchor}
        speaking={p.snippetSpeaking}
        onCopy={(text) => {
          p.setSelectionAnchor(null);
          void p.onCopyText(text, "已复制选中文本");
        }}
        onQuoteToComposer={p.onQuoteSelectionToComposer}
        onRewriteWithDirector={p.onRewriteSelectionWithDirector}
        onAppendToNotes={(text) => void p.onAppendSelectionToNotes(text)}
        onAddToWorldbook={p.onAddSelectionToWorldbook}
        onSpeakSnippet={
          p.isMobileRuntime ? undefined : (text) => void p.onSpeakSelectionSnippet(text)
        }
      />

      {/* Semantic Sunlit-Parchment Context Menu (Shift+Right-Click preserves native menu) */}
      <TheaterContextMenu menu={p.contextMenu} onClose={() => p.setContextMenu(null)} />

      {/* Clickable Chapter Navigator & Quick Delete Modal (`CAPUT X · Y`) */}
      <TheaterChapterJumpModal
        open={p.chapterJumpOpen}
        entries={p.chapterIndexEntries}
        activeIndex={p.activePageIndex}
        busy={p.sending || p.deletingChapter}
        canDelete={p.storyNodes.length > 1}
        onJumpToPage={p.onJumpToPage}
        onRequestDelete={(entry) => {
          p.setChapterJumpOpen(false);
          p.onRequestDeleteChapter(entry);
        }}
        onClose={() => p.setChapterJumpOpen(false)}
      />

      {/* Calm Single-Chapter Stitch vs Subtree Prune Delete Confirmation Modal */}
      <TheaterDeleteChapterModal
        target={p.pendingDeleteChapter}
        busy={p.deletingChapter}
        onConfirm={(nodeId, mode) => void p.onDeleteTreeNode(nodeId, mode)}
        onCancel={() => p.setPendingDeleteChapter(null)}
      />

      {/* Keyboard Shortcuts & Interaction Cheat-Sheet Modal (`?`) */}
      <TheaterShortcutsHelpModal
        open={p.shortcutsHelpOpen}
        onClose={() => p.setShortcutsHelpOpen(false)}
      />

      {/* Two-Column Sunlit Parchment Opening Greeting Picker Modal (Lazy-loaded) */}
      {p.openingPickerState &&
        (() => {
          const pickerCard = p.openingPickerState.card;
          const pickerOpenings =
            p.openingPickerState.mode === "switch_current" && pickerCard.id === p.activeCard?.id
              ? p.classifiedActiveOpenings
              : classifyCardOpenings(pickerCard);
          const pickerCurrentIndex =
            p.openingPickerState.mode === "switch_current"
              ? p.currentOpeningGreetingIndex
              : (p.greetingSelections[pickerCard.id] ??
                pickRecommendedDefaultGreetingIndex(pickerOpenings));
          return (
            <React.Suspense fallback={null}>
              <TheaterOpeningPickerModal
                open={true}
                cardName={pickerCard.name}
                openings={pickerOpenings}
                currentIndex={pickerCurrentIndex}
                mode={p.openingPickerState.mode}
                busy={p.switchingGreeting || p.sending}
                onSelect={(idx, startImmediately) => {
                  if (p.openingPickerState?.mode === "switch_current") {
                    if (idx === p.currentOpeningGreetingIndex) {
                      p.setOpeningPickerState(null);
                      return;
                    }
                    void p.onSwitchOpeningGreeting(idx);
                  } else {
                    p.setGreetingSelections((prev) => ({ ...prev, [pickerCard.id]: idx }));
                    p.setOpeningPickerState(null);
                    if (startImmediately) {
                      void p.onCreateSessionForCard(pickerCard.id, idx);
                    } else {
                      p.showNotice(`已为「${pickerCard.name}」选定开场白 #${idx + 1}`);
                    }
                  }
                }}
                onClose={() => p.setOpeningPickerState(null)}
              />
            </React.Suspense>
          );
        })()}

      {/* Unified Lazy Card Gallery Modal (`图库`) */}
      {p.galleryOpen && p.activeCard && (
        <React.Suspense fallback={null}>
          <TheaterGalleryModal
            open={true}
            lightboxOpen={Boolean(p.lightboxState)}
            cardName={p.activeCard.name}
            items={p.cardGalleryItems}
            localScan={p.localGalleryScan}
            loadingLocal={p.loadingLocalGallery}
            autoCacheEnabled={p.galleryAutoCacheOn}
            downloadProgress={p.galleryDownloadProgress}
            onToggleAutoCache={(next) => {
              p.setGalleryAutoCacheOn(next);
              setGalleryAutoCacheEnabled(next);
              p.showNotice(
                next
                  ? "已开启「看过即存」：浏览正文时加载成功的外链插图会自动保存到本地图包"
                  : "已关闭「看过即存」",
              );
            }}
            onDownloadRemoteUrls={(urls) => p.onDownloadGalleryUrls(urls, true)}
            onCancelDownload={() => {
              p.galleryDownloadCancelRef.current = true;
            }}
            onBindLocalDir={async (dirPath) => {
              if (!p.activeCard) return;
              try {
                const scan = await theaterApi.setCardGalleryDir(p.activeCard.id, dirPath);
                p.setLocalGalleryScan(scan);
                setActiveLocalGalleryFiles(scan);
                p.showNotice(
                  dirPath
                    ? `已绑定本地图包目录（扫描到 ${scan.files.length} 张图片）`
                    : `已恢复默认图包目录（${scan.files.length} 张图片）`,
                );
              } catch (err) {
                p.showNotice(`绑定图包目录失败：${String(err)}`);
              }
            }}
            onOpenLocalDir={async () => {
              if (!p.activeCard) return;
              try {
                const res = await theaterApi.openCardGalleryDir(p.activeCard.id);
                p.showNotice(`已打开图包目录：${res.directory}`);
              } catch (err) {
                p.showNotice(`打开目录失败：${String(err)}`);
              }
            }}
            onRefreshLocal={async () => {
              if (!p.activeCard) return;
              await p.onRefreshLocalGallery(p.activeCard.id);
              p.showNotice("已重新扫描本地图包");
            }}
            onOpenLightbox={(list, idx) => p.setLightboxState({ items: list, index: idx })}
            onClose={() => p.setGalleryOpen(false)}
          />
        </React.Suspense>
      )}

      {/* Unified Multi-Image Full-Screen Lightbox */}
      {p.lightboxState && (
        <React.Suspense fallback={null}>
          <TheaterLightboxOverlay
            items={p.lightboxState.items}
            index={p.lightboxState.index}
            onChangeIndex={(nextIndex) =>
              p.setLightboxState((prev) => (prev ? { ...prev, index: nextIndex } : null))
            }
            onSaveToLocal={async (url) => {
              if (!p.activeCard?.id) return;
              try {
                const rep = await theaterApi.downloadCardGalleryImages(p.activeCard.id, [url]);
                if (rep.scan) {
                  p.setLocalGalleryScan(rep.scan);
                  setActiveLocalGalleryFiles(rep.scan);
                  const freshLocal = resolveLocalGalleryOverride(url);
                  if (freshLocal) {
                    p.setLightboxState((prev) =>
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
                  p.showNotice("已将此插图保存到本卡本地图包");
                } else if (rep.skipped > 0) {
                  p.showNotice("本地图包中已存在同名图片");
                } else {
                  p.showNotice(`保存失败：${rep.failures?.[0]?.reason || "远端图床不可达"}`);
                }
              } catch (err) {
                p.showNotice(`保存失败：${String(err)}`);
              }
            }}
            onClose={() => p.setLightboxState(null)}
            onNotice={p.showNotice}
          />
        </React.Suspense>
      )}

      {/* Top-Bar First-Class Preset Tuning Drawer (`预设调优台`) */}
      {p.presetTuningOpen && p.activePreset && (
        <React.Suspense fallback={null}>
          <TheaterPresetTuningDrawer
            open={true}
            preset={p.activePreset}
            saving={p.savingPresetTuning}
            onSavePreset={async (nextPreset) => {
              p.setSavingPresetTuning(true);
              try {
                const saved = await theaterApi.savePreset(nextPreset);
                p.setTheaterSnapshot((prev) =>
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
                p.showNotice(`保存预设调整失败：${String(err)}`);
              } finally {
                p.setSavingPresetTuning(false);
              }
            }}
            onOpenFullCodex={() => {
              p.setPresetTuningOpen(false);
              p.setCodexInitialSection("presets");
              p.setCodexInitialPresetSubTab("basic");
              p.setCodexOpen(true);
            }}
            onClose={() => p.setPresetTuningOpen(false)}
          />
        </React.Suspense>
      )}

      {/* PC <-> Android Story-Tree Sync & Offline SVG QR Pairing Modal */}
      {p.syncOpen && (
        <React.Suspense fallback={null}>
          <TheaterSyncModal
            open={true}
            isMobileRuntime={p.isMobileRuntime}
            onClose={() => p.setSyncOpen(false)}
            onSyncCompleted={p.onSyncCompleted}
            onShowNotice={p.showNotice}
          />
        </React.Suspense>
      )}

      {/* Full Event CG Overlay */}
      {p.cgOverlayPath && (
        <div
          onClick={() => {
            theaterFoley.playClick("soft");
            p.setCgOverlayPath(null);
          }}
          className="fixed inset-0 z-[92] bg-[#17131C]/92 flex flex-col items-center justify-center p-8 cursor-pointer"
        >
          <img
            src={convertFileSrc(p.cgOverlayPath)}
            alt="Event CG"
            className="max-w-full max-h-[82vh] rounded-2xl shadow-2xl border-2 border-[#C5A265]/65"
          />
          <span className="mt-3 text-xs text-[#E6CA8E]">点击任意处返回《妮可冒险谭》</span>
        </div>
      )}
    </>
  );
};
