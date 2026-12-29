import { useCallback } from "react";
import type {
  TheaterCharacterCard,
  TheaterPreset,
  TheaterRenderMode,
  TheaterSession,
  TheaterStoryNode,
} from "../../../Service/theaterApi";
import type { CodexSection } from "../TheaterCodexView";
import type {
  TheaterChapterIndexEntry,
  TheaterContextMenuItem,
  TheaterContextMenuState,
  TheaterSelectionAnchor,
} from "../TheaterInteractionOverlays";
import { getActiveTheaterSelectionText } from "../theaterMarkdownCore";

export interface UseTheaterContextMenusParams {
  manuscriptScrollRef: React.RefObject<HTMLDivElement | null>;
  activeCard: TheaterCharacterCard | null;
  activePreset: TheaterPreset | null;
  activeSession: TheaterSession | null;
  activePageIndex: number;
  activeTurnDisplayText: string;
  activeTurnRawSource: string;
  chapterIndexEntries: TheaterChapterIndexEntry[];
  currentNodeSiblingsCount: number;
  currentSiblingIdx: number;
  currentStoryNode: TheaterStoryNode | null;
  effectiveRenderPipeline: "grimoire" | "tavern_compat";
  isViewingHistory: boolean;
  sending: boolean;
  snippetSpeaking: boolean;
  storyNodesCount: number;
  setSelectionAnchor: React.Dispatch<React.SetStateAction<TheaterSelectionAnchor | null>>;
  setContextMenu: React.Dispatch<React.SetStateAction<TheaterContextMenuState | null>>;
  setSearchOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setCodexInitialSection: React.Dispatch<React.SetStateAction<CodexSection>>;
  setCodexInitialPresetSubTab: React.Dispatch<
    React.SetStateAction<"basic" | "tuning" | "spreset" | undefined>
  >;
  setCodexOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setDrawerOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setExpandedCardIds: React.Dispatch<React.SetStateAction<Record<string, boolean>>>;
  setEditingVoiceCardId: React.Dispatch<React.SetStateAction<string | null>>;
  setShortcutsHelpOpen: React.Dispatch<React.SetStateAction<boolean>>;
  closeAllSubPanels?: (except?: "drawer" | "codex" | "shortcutHelp") => boolean;
  copyTextToClipboard: (text: string, noticeMsg: string) => Promise<void>;
  handleQuoteSelectionToComposer: (text: string) => void;
  handleRewriteSelectionWithDirector: (text: string) => void;
  handleAppendSelectionToNotes: (text: string) => Promise<void>;
  handleAddSelectionToWorldbook: (text: string) => void;
  handleSpeakSelectionSnippet: (text: string) => Promise<void>;
  handleStartEditCurrentPage: () => void;
  handleContinueCurrentPage: () => Promise<void>;
  handleRegenerateCurrentPage: () => Promise<void>;
  handleSwitchSiblingDraft: (delta: -1 | 1) => void;
  handleSelectTreeNode: (nodeId: string, keepPage: boolean) => Promise<void>;
  requestDeleteChapter: (entry: TheaterChapterIndexEntry) => void;
  handleOpenCgStudio: () => Promise<void>;
  handleSetCardRenderMode: (mode: TheaterRenderMode) => Promise<void>;
}

/**
 * Semantic right-click context menu builders for the reading manuscript and character frontispiece
 * (Shift+Right-Click preserves native browser context menu).
 */
export function useTheaterContextMenus({
  manuscriptScrollRef,
  activeCard,
  activePreset,
  activeSession,
  activePageIndex,
  activeTurnDisplayText,
  activeTurnRawSource,
  chapterIndexEntries,
  currentNodeSiblingsCount,
  currentSiblingIdx,
  currentStoryNode,
  effectiveRenderPipeline,
  isViewingHistory,
  sending,
  snippetSpeaking,
  storyNodesCount,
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
}: UseTheaterContextMenusParams) {
  const handleManuscriptContextMenu = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      if (e.shiftKey) return; // Shift + Right-Click opens native browser menu
      const composedPath =
        typeof e.nativeEvent?.composedPath === "function"
          ? e.nativeEvent.composedPath()
          : [e.target];
      const textInputTypes = new Set([
        "",
        "text",
        "search",
        "url",
        "tel",
        "email",
        "password",
        "number",
      ]);

      let traversedShadowRoot: ShadowRoot | null = null;
      for (const node of composedPath) {
        if (node instanceof ShadowRoot && !traversedShadowRoot) {
          traversedShadowRoot = node;
          continue;
        }
        // Let `useTheaterEditContextMenu` handle images (including inline CG / Shadow DOM images)
        if (node instanceof HTMLImageElement) {
          return;
        }
        if (node instanceof HTMLElement) {
          if (
            node.tagName === "TEXTAREA" ||
            node.isContentEditable ||
            (node instanceof HTMLInputElement &&
              textInputTypes.has((node.type || "").toLowerCase()))
          ) {
            return;
          }
        }
      }

      const isNodeInsideManuscript = (node: Node | null): boolean => {
        const root = manuscriptScrollRef.current;
        if (!root || !node) return false;
        let cur: Node | null = node;
        while (cur) {
          if (cur === root) return true;
          if (cur.parentNode) {
            cur = cur.parentNode;
          } else if (cur instanceof ShadowRoot) {
            cur = cur.host;
          } else {
            break;
          }
        }
        return false;
      };

      const shadowSel =
        traversedShadowRoot &&
        typeof (
          traversedShadowRoot as ShadowRoot & { getSelection?: () => Selection | null }
        ).getSelection === "function"
          ? (
              traversedShadowRoot as ShadowRoot & { getSelection?: () => Selection | null }
            ).getSelection?.() ?? null
          : null;
      const docSel = window.getSelection();
      const shadowSelectedText =
        shadowSel && !shadowSel.isCollapsed ? shadowSel.toString().trim() : "";
      const docSelectedText =
        docSel && !docSel.isCollapsed && isNodeInsideManuscript(docSel.anchorNode)
          ? docSel.toString().trim()
          : "";
      const selectedText =
        shadowSelectedText ||
        docSelectedText ||
        getActiveTheaterSelectionText(manuscriptScrollRef.current);

      e.preventDefault();
      e.stopPropagation();

      if (selectedText) {
        setSelectionAnchor(null);
        const items: TheaterContextMenuItem[] = [
          {
            id: "sel_copy",
            label: "复制选中文本",
            shortcut: "Ctrl+C",
            onSelect: () => void copyTextToClipboard(selectedText, "已复制选中文本"),
          },
          {
            id: "sel_quote",
            label: "引用到输入框回应",
            onSelect: () => handleQuoteSelectionToComposer(selectedText),
          },
          {
            id: "sel_rewrite",
            label: "设为导戏局部改写目标",
            onSelect: () => handleRewriteSelectionWithDirector(selectedText),
          },
          {
            id: "sel_notes",
            label: "记入「备忘 · 自由手记」",
            dividerBefore: true,
            disabled: !activeSession,
            onSelect: () => void handleAppendSelectionToNotes(selectedText),
          },
          {
            id: "sel_wb",
            label: "收录为世界书词条",
            onSelect: () => handleAddSelectionToWorldbook(selectedText),
          },
          {
            id: "sel_speak",
            label: snippetSpeaking ? "停止朗读选中片段" : "朗读选中片段",
            dividerBefore: true,
            onSelect: () => void handleSpeakSelectionSnippet(selectedText),
          },
        ];
        setContextMenu({
          x: e.clientX,
          y: e.clientY,
          title: `选区（${selectedText.length} 字）`,
          items,
        });
        return;
      }

      const items: TheaterContextMenuItem[] = [
        {
          id: "ms_edit",
          label: "润色本页手稿",
          shortcut: "E",
          disabled: !currentStoryNode || sending,
          onSelect: () => handleStartEditCurrentPage(),
        },
        {
          id: "ms_continue",
          label: "原地续写本页",
          shortcut: "C",
          disabled: !currentStoryNode || sending,
          onSelect: () => void handleContinueCurrentPage(),
        },
        {
          id: "ms_regen",
          label: "重演新版草稿",
          shortcut: "R",
          disabled: !currentStoryNode || sending,
          onSelect: () => void handleRegenerateCurrentPage(),
        },
      ];

      if (currentNodeSiblingsCount > 1) {
        items.push(
          {
            id: "ms_prev_draft",
            label: `上一版草稿（${currentSiblingIdx + 1}/${currentNodeSiblingsCount}）`,
            shortcut: "[",
            dividerBefore: true,
            disabled: currentSiblingIdx <= 0 || sending,
            onSelect: () => handleSwitchSiblingDraft(-1),
          },
          {
            id: "ms_next_draft",
            label: `下一版草稿（${currentSiblingIdx + 1}/${currentNodeSiblingsCount}）`,
            shortcut: "]",
            disabled: currentSiblingIdx >= currentNodeSiblingsCount - 1 || sending,
            onSelect: () => handleSwitchSiblingDraft(1),
          },
        );
      }

      if (isViewingHistory && currentStoryNode) {
        items.push({
          id: "ms_branch",
          label: "从此页分岔继续",
          accent: true,
          dividerBefore: currentNodeSiblingsCount <= 1,
          disabled: sending,
          onSelect: () => void handleSelectTreeNode(currentStoryNode.id, false),
        });
      }

      items.push(
        {
          id: "ms_copy_prose",
          label: "复制本页正文",
          dividerBefore: true,
          disabled: !activeTurnDisplayText.trim(),
          onSelect: () => void copyTextToClipboard(activeTurnDisplayText, "已复制本页正文"),
        },
        {
          id: "ms_copy_raw",
          label: "复制原始手稿（含标签）",
          disabled: !activeTurnRawSource.trim(),
          onSelect: () => void copyTextToClipboard(activeTurnRawSource, "已复制本页原始手稿"),
        },
        {
          id: "ms_search",
          label: "篇内全文检索",
          shortcut: "Ctrl+F",
          dividerBefore: true,
          onSelect: () => setSearchOpen(true),
        },
        {
          id: "ms_inspector",
          label: "拼装透视查看本页上下文",
          disabled: !activeSession,
          onSelect: () => {
            if (closeAllSubPanels && !closeAllSubPanels("codex")) return;
            setCodexInitialSection("inspector");
            setCodexInitialPresetSubTab(undefined);
            setCodexOpen(true);
          },
        },
        {
          id: "ms_delete_page",
          label:
            currentNodeSiblingsCount > 1
              ? "删除当前版草稿"
              : `删除第 ${Math.max(1, activePageIndex + 1)} 幕`,
          shortcut: "Shift+Del",
          accent: true,
          dividerBefore: true,
          disabled: !currentStoryNode || sending || storyNodesCount <= 1,
          onSelect: () => {
            const entry = chapterIndexEntries[activePageIndex];
            if (entry) requestDeleteChapter(entry);
          },
        },
      );

      setContextMenu({
        x: e.clientX,
        y: e.clientY,
        title: `第 ${Math.max(1, activePageIndex + 1)} 页 · 手稿操作`,
        items,
      });
    },
    [
      manuscriptScrollRef,
      activePageIndex,
      activeSession,
      activeTurnDisplayText,
      activeTurnRawSource,
      chapterIndexEntries,
      copyTextToClipboard,
      currentNodeSiblingsCount,
      currentSiblingIdx,
      currentStoryNode,
      handleAddSelectionToWorldbook,
      handleAppendSelectionToNotes,
      handleContinueCurrentPage,
      handleQuoteSelectionToComposer,
      handleRegenerateCurrentPage,
      handleRewriteSelectionWithDirector,
      handleSelectTreeNode,
      handleSpeakSelectionSnippet,
      handleStartEditCurrentPage,
      handleSwitchSiblingDraft,
      isViewingHistory,
      requestDeleteChapter,
      sending,
      snippetSpeaking,
      storyNodesCount,
      setSelectionAnchor,
      setContextMenu,
      setSearchOpen,
      setCodexInitialSection,
      setCodexInitialPresetSubTab,
      setCodexOpen,
      closeAllSubPanels,
    ],
  );

  const handleCardContextMenu = useCallback(
    (e: React.MouseEvent<HTMLElement>) => {
      if (e.shiftKey || !activeCard) return;
      e.preventDefault();
      e.stopPropagation();
      const items: TheaterContextMenuItem[] = [
        {
          id: "card_cg",
          label: "打开本幕插画工坊",
          disabled: !activeSession,
          onSelect: () => void handleOpenCgStudio(),
        },
        {
          id: "card_render_toggle",
          label:
            effectiveRenderPipeline === "grimoire"
              ? "切换为「酒馆原版」兼容渲染"
              : "切换为「书卷视图」羊皮纸排版",
          onSelect: () =>
            void handleSetCardRenderMode(
              effectiveRenderPipeline === "grimoire" ? "tavern_compat" : "grimoire",
            ),
        },
        {
          id: "card_voice",
          label: "调整角色声线绑定",
          dividerBefore: true,
          onSelect: () => {
            if (closeAllSubPanels && !closeAllSubPanels("drawer")) return;
            setDrawerOpen(true);
            setExpandedCardIds((prev) => ({ ...prev, [activeCard.id]: true }));
            setEditingVoiceCardId(activeCard.id);
          },
        },
        {
          id: "card_codex",
          label: "打开藏书阁预设与 SPreset",
          onSelect: () => {
            if (closeAllSubPanels && !closeAllSubPanels("codex")) return;
            setCodexInitialSection("presets");
            setCodexInitialPresetSubTab(activePreset?.spreset ? "spreset" : "basic");
            setCodexOpen(true);
          },
        },
        {
          id: "card_shortcuts",
          label: "快捷键与交互速查",
          shortcut: "?",
          dividerBefore: true,
          onSelect: () => {
            if (closeAllSubPanels && !closeAllSubPanels("shortcutHelp")) return;
            setShortcutsHelpOpen(true);
          },
        },
      ];
      setContextMenu({
        x: e.clientX,
        y: e.clientY,
        title: activeCard.name,
        items,
      });
    },
    [
      activeCard,
      activePreset?.spreset,
      activeSession,
      effectiveRenderPipeline,
      handleOpenCgStudio,
      handleSetCardRenderMode,
      setDrawerOpen,
      setExpandedCardIds,
      setEditingVoiceCardId,
      setCodexInitialSection,
      setCodexInitialPresetSubTab,
      setCodexOpen,
      setShortcutsHelpOpen,
      closeAllSubPanels,
      setContextMenu,
    ],
  );

  return {
    handleManuscriptContextMenu,
    handleCardContextMenu,
  };
}
