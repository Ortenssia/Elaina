import { useEffect, useRef } from "react";
import {
  theaterApi,
  type TheaterCharacterCard,
  type TheaterStageBeat,
  type TheaterStoryNode,
} from "../../../Service/theaterApi";
import type { CardGalleryItem } from "../cardGallery";
import { confirmTheaterAction } from "../theaterConfirmStore";
import type { CodexSection, TheaterCodexWorldbookJump } from "../TheaterCodexView";
import type {
  TheaterChapterIndexEntry,
  TheaterContextMenuState,
  TheaterPendingDeleteChapter,
  TheaterSelectionAnchor,
} from "../TheaterInteractionOverlays";

export interface UseTheaterKeyboardShortcutsParams {
  activePageIndex: number;
  activeSessionIdRef: React.MutableRefObject<string | null>;
  sendingRef: React.MutableRefObject<boolean>;
  stoppingRef: React.MutableRefObject<boolean>;
  workshopDirtyRef: React.MutableRefObject<boolean>;
  editDirtyEscConfirmRef: React.MutableRefObject<number>;
  manuscriptScrollRef: React.RefObject<HTMLDivElement | null>;
  advanceBeat: () => void;
  backlogOpen: boolean;
  beatRevealDone: boolean;
  cgGenerating: boolean;
  cgOverlayPath: string | null;
  cgStudioOpen: boolean;
  chapterIndexEntries: TheaterChapterIndexEntry[];
  chapterJumpOpen: boolean;
  clampedBeatIndex: number;
  codexOpen: boolean;
  consciousnessOpen: boolean;
  contextMenu: TheaterContextMenuState | null;
  currentBeat: TheaterStageBeat | null;
  currentBeatsLength: number;
  currentNodeHasChildren?: boolean;
  currentStoryNode: TheaterStoryNode | null;
  deletingChapter: boolean;
  directorPopoverOpen: boolean;
  drawerOpen: boolean;
  editProseDraft: string;
  editUserDraft: string;
  editingNodeId: string | null;
  flipToNextPage: () => void;
  flipToPreviousPage: () => void;
  galleryOpen: boolean;
  handleAdjustFontSize: (delta: 1 | -1 | "reset") => void;
  handleContinueCurrentPage: () => Promise<void>;
  handleQuickDeleteCurrentPage?: (nodeId: string, mode: "single" | "prune") => Promise<void> | void;
  handleRegenerateCurrentPage: () => Promise<void>;
  handleSaveEditCurrentPage: () => Promise<void>;
  handleStartEditCurrentPage: () => void;
  handleStopGeneration?: () => Promise<void>;
  handleSwitchSiblingDraft: (delta: -1 | 1) => void;
  toggleSubPanel?: (
    panel: "drawer" | "notes" | "codex" | "branchTree",
    opts?: { codexSection?: CodexSection },
  ) => void;
  isViewingHistory: boolean;
  jumpToPage: (idx: number) => void;
  lightboxState: { items: CardGalleryItem[]; index: number } | null;
  localPopoverBlocking?: boolean;
  metricsPopoverOpen: boolean;
  modelMenuOpen: boolean;
  notesOpen: boolean;
  openingPickerState: { card: TheaterCharacterCard; mode: "switch_current" | "pick_for_new" } | null;
  pendingDeleteChapter: TheaterPendingDeleteChapter | null;
  presetTuningOpen: boolean;
  requestDeleteChapter: (entry: TheaterChapterIndexEntry) => void;
  searchOpen: boolean;
  selectionAnchor: TheaterSelectionAnchor | null;
  sending: boolean;
  shortcutsHelpOpen: boolean;
  syncOpen: boolean;
  quickReplyBarOpen?: boolean;
  dockOverlayOpen?: boolean;
  onCloseStatusDock?: () => void;
  showNotice: (msg: string) => void;
  sparksPopoverOpen: boolean;
  storyNodesLength: number;
  toolkitMenuOpen: boolean;
  totalPages: number;
  triggerPageFlip: (mode: "chapter" | "chapter-back" | "leaf", playSound: boolean) => void;
  viewMenuOpen: boolean;
  viewingPageIndex: number | null;
  wideWidgetModalOpen: boolean;
  workshopOpen: boolean;
  setBacklogOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setBeatIndex: React.Dispatch<React.SetStateAction<number>>;
  setCgOverlayPath: React.Dispatch<React.SetStateAction<string | null>>;
  setCgStudioOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setChapterJumpOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setCodexInitialModelTarget: React.Dispatch<
    React.SetStateAction<{ provider: string; model: string } | null>
  >;
  setCodexInitialPresetSubTab: React.Dispatch<
    React.SetStateAction<"basic" | "tuning" | "spreset" | undefined>
  >;
  setCodexInitialSection: React.Dispatch<React.SetStateAction<CodexSection>>;
  setCodexInitialWorldbookSeed: React.Dispatch<
    React.SetStateAction<{ id: number; name: string; content: string } | null>
  >;
  setCodexInitialWorldbookJump?: React.Dispatch<
    React.SetStateAction<TheaterCodexWorldbookJump | null>
  >;
  setCodexOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setConsciousnessOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setComposerCollapsed: React.Dispatch<React.SetStateAction<boolean>>;
  setComposerFocusNonce: React.Dispatch<React.SetStateAction<number>>;
  setContextMenu: React.Dispatch<React.SetStateAction<TheaterContextMenuState | null>>;
  setDirectorPopoverOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setDrawerOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setEditingNodeId: React.Dispatch<React.SetStateAction<string | null>>;
  setGalleryOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setLightboxState: React.Dispatch<
    React.SetStateAction<{ items: CardGalleryItem[]; index: number } | null>
  >;
  setMetricsPopoverOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setModelMenuOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setNotesOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setOpeningPickerState: React.Dispatch<
    React.SetStateAction<{
      card: TheaterCharacterCard;
      mode: "switch_current" | "pick_for_new";
    } | null>
  >;
  setPendingDeleteChapter: React.Dispatch<React.SetStateAction<TheaterPendingDeleteChapter | null>>;
  setPresetTuningOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setSearchOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setSelectionAnchor: React.Dispatch<React.SetStateAction<TheaterSelectionAnchor | null>>;
  setShortcutsHelpOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setSyncOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setQuickReplyBarOpen?: React.Dispatch<React.SetStateAction<boolean>>;
  setSparksPopoverOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setStopping: React.Dispatch<React.SetStateAction<boolean>>;
  setToolkitMenuOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setViewMenuOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setViewingPageIndex: React.Dispatch<React.SetStateAction<number | null>>;
  setVoiceOn: React.Dispatch<React.SetStateAction<boolean>>;
  setWideWidgetModalOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setWorkshopOpen: React.Dispatch<React.SetStateAction<boolean>>;
}

/**
 * Scoped global keyboard shortcut dispatcher for TheaterWindow:
 * handles in-place edit save/exit, layered Escape dismissal, Ctrl/Meta shortcuts,
 * and single-key reading navigation when focus is outside inputs/modals.
 */
export function useTheaterKeyboardShortcuts(p: UseTheaterKeyboardShortcutsParams): void {
  const doubleTapDeleteRef = useRef<{ nodeId: string; at: number } | null>(null);

  useEffect(() => {
    doubleTapDeleteRef.current = null;
  }, [p.currentStoryNode?.id]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inEditable = Boolean(
        target &&
          (target.tagName === "INPUT" ||
            target.tagName === "TEXTAREA" ||
            target.tagName === "SELECT" ||
            target.isContentEditable),
      );
      const inSlider = Boolean(
        target &&
          (target.getAttribute?.("role") === "slider" ||
            Boolean(target.closest?.('[role="slider"]'))),
      );
      const inInteractive = inEditable || inSlider;
      const ctrlOrMeta = e.ctrlKey || e.metaKey;

      // 1. In-place edit mode shortcuts (`Ctrl+S` / `Ctrl+Enter` save, `Esc` guarded exit)
      if (p.editingNodeId) {
        if (ctrlOrMeta && (e.key.toLowerCase() === "s" || e.key === "Enter")) {
          e.preventDefault();
          void p.handleSaveEditCurrentPage();
          return;
        }
        if (e.key === "Escape") {
          e.preventDefault();
          const originalCombined =
            p.currentStoryNode?.stageTurn.beats.map((b) => b.displayText).join("\n\n") ?? "";
          const isDirty =
            p.editProseDraft.trim() !== originalCombined.trim() ||
            (p.currentStoryNode?.userInput !== undefined &&
              p.editUserDraft !== (p.currentStoryNode.userInput ?? ""));
          const now = Date.now();
          if (isDirty && now - p.editDirtyEscConfirmRef.current > 2400) {
            p.editDirtyEscConfirmRef.current = now;
            p.showNotice("当前润色有未保存修改：按 Ctrl+S 保存，或再按一次 Esc 放弃");
            return;
          }
          p.editDirtyEscConfirmRef.current = 0;
          p.setEditingNodeId(null);
          return;
        }
        return;
      }

      // 2. Unified layered `Escape` dismissal (works cleanly across all layers)
      if (e.key === "Escape") {
        // Yield to already-handled Escape events (e.g. Radix Select portal DismissableLayer)
        if (e.defaultPrevented || document.querySelector("[data-elaina-select-content]")) {
          return;
        }
        if (p.contextMenu) {
          e.preventDefault();
          p.setContextMenu(null);
          return;
        }
        if (p.selectionAnchor) {
          e.preventDefault();
          p.setSelectionAnchor(null);
          window.getSelection()?.removeAllRanges();
          return;
        }
        if (p.pendingDeleteChapter) {
          e.preventDefault();
          if (!p.deletingChapter) p.setPendingDeleteChapter(null);
          return;
        }
        if (p.chapterJumpOpen) {
          e.preventDefault();
          p.setChapterJumpOpen(false);
          return;
        }
        if (p.shortcutsHelpOpen) {
          e.preventDefault();
          p.setShortcutsHelpOpen(false);
          return;
        }
        if (p.syncOpen) {
          e.preventDefault();
          p.setSyncOpen(false);
          return;
        }
        if (p.searchOpen) {
          e.preventDefault();
          p.setSearchOpen(false);
          return;
        }
        if (p.lightboxState) {
          e.preventDefault();
          p.setLightboxState(null);
          return;
        }
        if (p.presetTuningOpen) {
          e.preventDefault();
          p.setPresetTuningOpen(false);
          return;
        }
        if (p.galleryOpen) {
          e.preventDefault();
          p.setGalleryOpen(false);
          return;
        }
        if (p.openingPickerState) {
          e.preventDefault();
          p.setOpeningPickerState(null);
          return;
        }
        if (
          p.modelMenuOpen ||
          p.viewMenuOpen ||
          p.directorPopoverOpen ||
          p.sparksPopoverOpen ||
          p.toolkitMenuOpen ||
          p.metricsPopoverOpen
        ) {
          e.preventDefault();
          p.setModelMenuOpen(false);
          p.setViewMenuOpen(false);
          p.setDirectorPopoverOpen(false);
          p.setSparksPopoverOpen(false);
          p.setToolkitMenuOpen(false);
          p.setMetricsPopoverOpen(false);
          return;
        }
        if (p.wideWidgetModalOpen) {
          e.preventDefault();
          p.setWideWidgetModalOpen(false);
          return;
        }
        if (p.cgStudioOpen) {
          e.preventDefault();
          if (!p.cgGenerating) p.setCgStudioOpen(false);
          return;
        }
        if (p.cgOverlayPath) {
          e.preventDefault();
          p.setCgOverlayPath(null);
          return;
        }
        if (p.workshopOpen) {
          e.preventDefault();
          if (p.workshopDirtyRef.current) {
            void confirmTheaterAction({
              title: "离开写卡工坊？",
              message: "写卡工坊有尚未保存的修改，确定放弃修改并返回正页吗？",
              confirmLabel: "放弃并返回",
              cancelLabel: "继续编辑",
            }).then((ok) => {
              if (!ok) return;
              p.workshopDirtyRef.current = false;
              p.setWorkshopOpen(false);
            });
            return;
          }
          p.workshopDirtyRef.current = false;
          p.setWorkshopOpen(false);
          return;
        }
        if (p.codexOpen) {
          e.preventDefault();
          p.setCodexOpen(false);
          p.setCodexInitialPresetSubTab(undefined);
          p.setCodexInitialWorldbookSeed(null);
          p.setCodexInitialWorldbookJump?.(null);
          p.setCodexInitialModelTarget(null);
          return;
        }
        if (p.notesOpen) {
          e.preventDefault();
          p.setNotesOpen(false);
          return;
        }
        if (p.consciousnessOpen) {
          e.preventDefault();
          p.setConsciousnessOpen(false);
          return;
        }
        if (p.backlogOpen) {
          e.preventDefault();
          p.setBacklogOpen(false);
          return;
        }
        if (p.drawerOpen) {
          e.preventDefault();
          p.setDrawerOpen(false);
          return;
        }
        if (p.quickReplyBarOpen && p.setQuickReplyBarOpen) {
          e.preventDefault();
          p.setQuickReplyBarOpen(false);
          return;
        }
        if (p.dockOverlayOpen && p.onCloseStatusDock) {
          e.preventDefault();
          p.onCloseStatusDock();
          return;
        }
        if (p.sendingRef.current && p.activeSessionIdRef.current) {
          e.preventDefault();
          if (p.handleStopGeneration) {
            void p.handleStopGeneration();
          } else if (!p.stoppingRef.current) {
            p.stoppingRef.current = true;
            p.setStopping(true);
            void theaterApi.cancelTurn(p.activeSessionIdRef.current).catch((err) => {
              p.stoppingRef.current = false;
              p.setStopping(false);
              p.showNotice(`停笔指令发送失败：${String(err)}`);
            });
          }
          return;
        }
        if (doubleTapDeleteRef.current) {
          doubleTapDeleteRef.current = null;
          e.preventDefault();
          p.showNotice("已取消快捷删除");
          return;
        }
        return;
      }

      // Respect events already handled by focused child widgets (e.g. sliders, composer, overlays)
      if (e.defaultPrevented) return;

      // 3. Global Ctrl/Meta shortcuts
      if (ctrlOrMeta) {
        const keyLower = e.key.toLowerCase();
        if (keyLower === "f" && !p.codexOpen && !p.cgStudioOpen && !p.workshopOpen) {
          e.preventDefault();
          p.setSearchOpen((v) => !v);
          return;
        }
        if (keyLower === "1") {
          e.preventDefault();
          if (p.toggleSubPanel) p.toggleSubPanel("drawer");
          else p.setDrawerOpen((v) => !v);
          return;
        }
        if (keyLower === "2") {
          e.preventDefault();
          if (p.toggleSubPanel) p.toggleSubPanel("notes");
          else p.setNotesOpen((v) => !v);
          return;
        }
        if (keyLower === "3") {
          e.preventDefault();
          p.setCodexInitialPresetSubTab(undefined);
          if (p.toggleSubPanel) {
            p.toggleSubPanel("codex", { codexSection: "presets" });
          } else {
            p.setCodexInitialSection("presets");
            p.setCodexOpen((v) => !v);
          }
          return;
        }
        if (keyLower === "4") {
          e.preventDefault();
          if (p.toggleSubPanel) p.toggleSubPanel("branchTree");
          else p.setBacklogOpen((v) => !v);
          return;
        }
        if (e.key === "=" || e.key === "+") {
          e.preventDefault();
          p.handleAdjustFontSize(1);
          return;
        }
        if (e.key === "-") {
          e.preventDefault();
          p.handleAdjustFontSize(-1);
          return;
        }
        if (e.key === "0") {
          e.preventDefault();
          p.handleAdjustFontSize("reset");
          return;
        }
        const overlayOpen =
          p.codexOpen ||
          p.consciousnessOpen ||
          p.workshopOpen ||
          p.cgStudioOpen ||
          p.cgOverlayPath !== null ||
          p.wideWidgetModalOpen ||
          Boolean(p.openingPickerState) ||
          p.galleryOpen ||
          Boolean(p.lightboxState);
        if (
          e.shiftKey &&
          keyLower === "r" &&
          !inEditable &&
          !overlayOpen &&
          !p.sending &&
          p.currentStoryNode
        ) {
          e.preventDefault();
          void p.handleRegenerateCurrentPage();
          return;
        }
        if (
          e.shiftKey &&
          keyLower === "c" &&
          !inEditable &&
          !overlayOpen &&
          !p.sending &&
          p.currentStoryNode
        ) {
          e.preventDefault();
          void p.handleContinueCurrentPage();
          return;
        }
        return;
      }

      // 4. Allow `?` to toggle the shortcuts cheat-sheet OFF even while it is open
      if (!inEditable && !e.altKey && e.key === "?" && p.shortcutsHelpOpen) {
        e.preventDefault();
        p.setShortcutsHelpOpen(false);
        return;
      }

      // 5. Block single-key reading shortcuts when typing, interacting with a slider, or any modal/drawer/popover is open
      const modalBlocking =
        inInteractive ||
        p.codexOpen ||
        p.consciousnessOpen ||
        p.workshopOpen ||
        p.cgStudioOpen ||
        p.cgOverlayPath !== null ||
        p.wideWidgetModalOpen ||
        p.presetTuningOpen ||
        Boolean(p.openingPickerState) ||
        p.galleryOpen ||
        Boolean(p.lightboxState) ||
        p.syncOpen ||
        p.notesOpen ||
        p.backlogOpen ||
        p.drawerOpen ||
        p.shortcutsHelpOpen ||
        p.chapterJumpOpen ||
        Boolean(p.pendingDeleteChapter) ||
        Boolean(p.contextMenu) ||
        p.searchOpen ||
        p.modelMenuOpen ||
        p.viewMenuOpen ||
        p.directorPopoverOpen ||
        p.sparksPopoverOpen ||
        p.toolkitMenuOpen ||
        p.metricsPopoverOpen ||
        Boolean(p.localPopoverBlocking);
      if (modalBlocking) return;

      if (e.shiftKey && e.key === "Delete") {
        if (!p.sending && p.currentStoryNode && p.storyNodesLength > 1) {
          e.preventDefault();
          const entry = p.chapterIndexEntries[p.activePageIndex];
          if (entry) p.requestDeleteChapter(entry);
        }
        return;
      }

      if (e.altKey && e.key === "ArrowLeft") {
        e.preventDefault();
        p.handleSwitchSiblingDraft(-1);
        return;
      }
      if (e.altKey && e.key === "ArrowRight") {
        e.preventDefault();
        p.handleSwitchSiblingDraft(1);
        return;
      }
      if (e.altKey) return;

      if (e.key === "?") {
        e.preventDefault();
        p.setShortcutsHelpOpen((v) => !v);
      } else if (e.key === "/" || e.key === "i" || e.key === "I") {
        e.preventDefault();
        p.setComposerCollapsed(false);
        p.setComposerFocusNonce((n) => n + 1);
      } else if (e.key === "[") {
        e.preventDefault();
        p.handleSwitchSiblingDraft(-1);
      } else if (e.key === "]") {
        e.preventDefault();
        p.handleSwitchSiblingDraft(1);
      } else if (e.key === "Home") {
        e.preventDefault();
        if (p.totalPages > 1) p.jumpToPage(0);
      } else if (e.key === "End") {
        e.preventDefault();
        if (p.viewingPageIndex !== null) {
          p.setViewingPageIndex(null);
          p.setBeatIndex(0);
          p.triggerPageFlip("chapter", true);
        }
      } else if (e.key === "e" || e.key === "E") {
        if (!p.sending && p.currentStoryNode) {
          e.preventDefault();
          p.handleStartEditCurrentPage();
        }
      } else if (e.key === "r" || e.key === "R") {
        if (!p.sending && p.currentStoryNode) {
          e.preventDefault();
          void p.handleRegenerateCurrentPage();
        }
      } else if (e.key === "c" || e.key === "C") {
        if (!p.sending && p.currentStoryNode) {
          e.preventDefault();
          void p.handleContinueCurrentPage();
        }
      } else if (!e.shiftKey && (e.key === "d" || e.key === "D")) {
        if (e.repeat) return;
        if (p.sending || p.deletingChapter || !p.currentStoryNode) return;
        e.preventDefault();
        if (p.storyNodesLength <= 1) {
          p.showNotice("至少保留一页开篇章节，无法删除整篇唯一节点");
          return;
        }
        const now = Date.now();
        const nodeId = p.currentStoryNode.id;
        const entry = p.chapterIndexEntries[p.activePageIndex];
        const pageNumber = entry?.pageNumber ?? p.activePageIndex + 1;
        const armed = doubleTapDeleteRef.current;
        if (armed && armed.nodeId === nodeId && now - armed.at <= 2400) {
          doubleTapDeleteRef.current = null;
          if (p.handleQuickDeleteCurrentPage) {
            void p.handleQuickDeleteCurrentPage(nodeId, "single");
          } else if (entry) {
            p.requestDeleteChapter(entry);
          }
        } else {
          doubleTapDeleteRef.current = { nodeId, at: now };
          const hasChildren =
            p.currentNodeHasChildren ?? p.activePageIndex < p.totalPages - 1;
          p.showNotice(
            hasChildren
              ? `再按一次 D 键仅删第 ${pageNumber} 幕（保留后续章节）`
              : `再按一次 D 键删除第 ${pageNumber} 幕`,
          );
        }
      } else if (e.key === "m" || e.key === "M") {
        e.preventDefault();
        p.setVoiceOn((v) => {
          const next = !v;
          p.showNotice(next ? "已开启角色语音播报" : "已静音角色语音播报");
          return next;
        });
      } else if (e.code === "Space") {
        if (
          !p.isViewingHistory &&
          p.currentBeat &&
          (!p.beatRevealDone || p.clampedBeatIndex < p.currentBeatsLength - 1)
        ) {
          e.preventDefault();
          p.advanceBeat();
        }
      } else if (e.key === "ArrowLeft" || e.key === "PageUp" || e.code === "Numpad8") {
        e.preventDefault();
        p.flipToPreviousPage();
      } else if (e.key === "ArrowRight" || e.key === "PageDown" || e.code === "Numpad2") {
        e.preventDefault();
        p.flipToNextPage();
      } else if (e.key === "ArrowUp") {
        const el = p.manuscriptScrollRef.current;
        if (!el || el.scrollTop <= 2) {
          e.preventDefault();
          p.flipToPreviousPage();
        } else {
          e.preventDefault();
          el.scrollBy({ top: -96, behavior: "smooth" });
        }
      } else if (e.key === "ArrowDown") {
        const el = p.manuscriptScrollRef.current;
        if (!el || el.scrollTop + el.clientHeight >= el.scrollHeight - 2) {
          e.preventDefault();
          p.flipToNextPage();
        } else {
          e.preventDefault();
          el.scrollBy({ top: 96, behavior: "smooth" });
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    p.activePageIndex,
    p.advanceBeat,
    p.backlogOpen,
    p.beatRevealDone,
    p.cgGenerating,
    p.cgOverlayPath,
    p.cgStudioOpen,
    p.chapterIndexEntries,
    p.chapterJumpOpen,
    p.clampedBeatIndex,
    p.codexOpen,
    p.consciousnessOpen,
    p.contextMenu,
    p.currentBeat,
    p.currentBeatsLength,
    p.currentNodeHasChildren,
    p.currentStoryNode,
    p.deletingChapter,
    p.directorPopoverOpen,
    p.drawerOpen,
    p.editProseDraft,
    p.editUserDraft,
    p.editingNodeId,
    p.flipToNextPage,
    p.flipToPreviousPage,
    p.handleAdjustFontSize,
    p.handleContinueCurrentPage,
    p.handleQuickDeleteCurrentPage,
    p.handleRegenerateCurrentPage,
    p.handleSaveEditCurrentPage,
    p.handleStartEditCurrentPage,
    p.handleStopGeneration,
    p.handleSwitchSiblingDraft,
    p.toggleSubPanel,
    p.isViewingHistory,
    p.jumpToPage,
    p.metricsPopoverOpen,
    p.modelMenuOpen,
    p.viewMenuOpen,
    p.notesOpen,
    p.pendingDeleteChapter,
    p.presetTuningOpen,
    p.requestDeleteChapter,
    p.searchOpen,
    p.selectionAnchor,
    p.sending,
    p.shortcutsHelpOpen,
    p.syncOpen,
    p.quickReplyBarOpen,
    p.dockOverlayOpen,
    p.onCloseStatusDock,
    p.setCodexInitialWorldbookJump,
    p.setQuickReplyBarOpen,
    p.showNotice,
    p.sparksPopoverOpen,
    p.storyNodesLength,
    p.toolkitMenuOpen,
    p.totalPages,
    p.triggerPageFlip,
    p.viewingPageIndex,
    p.wideWidgetModalOpen,
    p.openingPickerState,
    p.galleryOpen,
    p.lightboxState,
    p.localPopoverBlocking,
    p.setConsciousnessOpen,
    p.workshopOpen,
  ]);
}
