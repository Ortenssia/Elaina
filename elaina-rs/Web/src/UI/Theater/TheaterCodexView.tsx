import { useEffect, useMemo, useRef, useState } from "react";
import {
  theaterApi,
  type TheaterCharacterCard,
  type TheaterInjectionPosition,
  type TheaterLorebookEntry,
  type TheaterLorebookHitTrace,
  type TheaterLorebookPosition,
  type TheaterOutputProtocolMode,
  type TheaterPrefillMode,
  type TheaterPreset,
  type TheaterPromptAssemblyTrace,
  type TheaterPromptBlock,
  type TheaterPromptRole,
  type TheaterRegexPlacement,
  type TheaterRegexScript,
  type TheaterRoleMergeStrategy,
  type TheaterSession,
  type TheaterStateSnapshot,
  type TheaterWorldbook,
} from "../../Service/theaterApi";
import { parseTheaterInlineRuns, type TheaterWorldbookGlossTerm } from "./theaterRichText";
import { renderTheaterStyledRun } from "./TheaterStyledRun";
import {
  applyPalettePreset,
  createDefaultTypographyConfig,
  loadTheaterTypographyConfig,
  PARCHMENT_INK_SWATCHES,
  saveTheaterTypographyConfig,
  SEMANTIC_ROLE_META,
  subscribeTheaterTypography,
  TYPOGRAPHY_PALETTE_PRESETS,
  type TheaterRoleStyle,
  type TheaterSemanticRole,
  type TheaterTypographyConfig,
} from "./theaterTypography";

type CodexSection = "presets" | "worldbooks" | "regex" | "typography" | "inspector";

const TYPOGRAPHY_PREVIEW_SAMPLE = `【黄昏 · 旧教学楼心理社活动室】
夕阳穿过百叶窗，在木桌上拉出细长的暖金格纹。（她将刚泡好的红茶推到桌沿，眼尾弯起一道温柔的弧度）
“学弟，这本《妮可冒险谭》里夹着的『星尘胸针』，你刚才一直盯着看呢。”
（她退开半步，声音轻轻飘过来）不过学弟，你要是哪天待着觉得闷了，心理社活动室随时欢迎你来。`;

const TYPOGRAPHY_PREVIEW_TERMS: TheaterWorldbookGlossTerm[] = [
  {
    term: "心理社活动室",
    entryName: "心理社活动室",
    worldbookName: "示例世界书",
    content: "位于旧教学楼三层东侧，朝西的落地窗在黄昏时会洒满暖金色斜阳，茶柜里常备伯爵红茶。",
  },
];

export interface TheaterCodexViewProps {
  /** When embedded inside SettingsPanel (`星相仪`), runs standalone without requiring an active Theater session. */
  embeddedInSettings?: boolean;
  snapshot?: TheaterStateSnapshot | null;
  activeSession?: TheaterSession | null;
  activeCard?: TheaterCharacterCard | null;
  onRefreshState?: () => Promise<void>;
  onSessionUpdated?: (session: TheaterSession) => void;
  onClose?: () => void;
  initialSection?: CodexSection;
}

function makeClientId(prefix: string): string {
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 7)}`;
}

const ROLE_LABEL: Record<TheaterPromptRole, string> = {
  system: "SYS",
  user: "USR",
  assistant: "AST",
};

const POS_LABEL: Record<TheaterLorebookPosition, string> = {
  before_char: "角色前",
  after_char: "角色后",
  at_depth: "深度 @D",
};

export function TheaterCodexView({
  embeddedInSettings = false,
  snapshot: externalSnapshot,
  activeSession = null,
  activeCard = null,
  onRefreshState,
  onSessionUpdated,
  onClose,
  initialSection = "presets",
}: TheaterCodexViewProps) {
  const [localSnapshot, setLocalSnapshot] = useState<TheaterStateSnapshot | null>(
    externalSnapshot ?? null,
  );
  const snapshot = externalSnapshot ?? localSnapshot;

  const [section, setSection] = useState<CodexSection>(initialSection);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Preset editor state
  const [selectedPresetId, setSelectedPresetId] = useState<string>("");
  const [presetDraft, setPresetDraft] = useState<TheaterPreset | null>(null);
  const [expandedBlockId, setExpandedBlockId] = useState<string | null>(null);

  // Worldbook editor state (`"card:<id>"` for card-embedded lorebook, or worldbook.id)
  const [selectedWbKey, setSelectedWbKey] = useState<string>("");
  const [wbDraft, setWbDraft] = useState<TheaterWorldbook | null>(null);
  const [cardLoreDraft, setCardLoreDraft] = useState<TheaterLorebookEntry[]>([]);
  const [selectedEntryId, setSelectedEntryId] = useState<string>("");
  const [wbTestInput, setWbTestInput] = useState("");
  const [wbTestHits, setWbTestHits] = useState<TheaterLorebookHitTrace[] | null>(null);

  // Regex editor state
  const [regexScope, setRegexScope] = useState<"global" | "card">("global");
  const [editingRegex, setEditingRegex] = useState<TheaterRegexScript | null>(null);

  // Inspector state
  const [previewInput, setPreviewInput] = useState("");
  const [previewTrace, setPreviewTrace] = useState<TheaterPromptAssemblyTrace | null>(null);
  const [expandedTraceMsgIdx, setExpandedTraceMsgIdx] = useState<number | null>(null);

  // Customizable Ink Typography state (live synced across TheaterWindow & SettingsPanel)
  const [typography, setTypography] = useState<TheaterTypographyConfig>(() =>
    loadTheaterTypographyConfig(),
  );

  useEffect(() => subscribeTheaterTypography(setTypography), []);

  const updateTypography = (next: TheaterTypographyConfig) => {
    setTypography(next);
    saveTheaterTypographyConfig(next);
  };

  const updateRoleStyle = (role: TheaterSemanticRole, patch: Partial<TheaterRoleStyle>) => {
    updateTypography({
      ...typography,
      presetId: "custom",
      roles: {
        ...typography.roles,
        [role]: {
          ...typography.roles[role],
          ...patch,
        },
      },
    });
  };

  const samplePreviewRuns = useMemo(
    () =>
      parseTheaterInlineRuns(TYPOGRAPHY_PREVIEW_SAMPLE, {
        worldbookTerms: typography.worldbookGlossEnabled ? TYPOGRAPHY_PREVIEW_TERMS : undefined,
        inferActionDialogue: typography.inferActionDialogue,
      }),
    [typography.worldbookGlossEnabled, typography.inferActionDialogue],
  );

  const presetImportRef = useRef<HTMLInputElement | null>(null);
  const wbImportRef = useRef<HTMLInputElement | null>(null);

  const reloadAll = async () => {
    if (onRefreshState) {
      await onRefreshState();
    } else {
      const next = await theaterApi.getState();
      setLocalSnapshot(next);
    }
  };

  useEffect(() => {
    if (!externalSnapshot) {
      theaterApi
        .getState()
        .then(setLocalSnapshot)
        .catch((err) => setNotice(`载入藏书阁失败：${String(err)}`));
    }
  }, [externalSnapshot]);

  useEffect(() => {
    if (activeSession?.lastPromptTrace && !previewTrace) {
      setPreviewTrace(activeSession.lastPromptTrace);
    }
  }, [activeSession?.id, activeSession?.lastPromptTrace]);

  const presets = useMemo(() => snapshot?.presets ?? [], [snapshot]);
  const worldbooks = useMemo(() => snapshot?.worldbooks ?? [], [snapshot]);
  const globalRegexScripts = useMemo(() => snapshot?.regexScripts ?? [], [snapshot]);
  const activePresetId = snapshot?.activePresetId ?? presets[0]?.id ?? "";

  // Sync selected preset draft
  useEffect(() => {
    if (presets.length === 0) return;
    const targetId =
      selectedPresetId && presets.some((p) => p.id === selectedPresetId)
        ? selectedPresetId
        : activeSession?.presetId && presets.some((p) => p.id === activeSession.presetId)
          ? activeSession.presetId
          : activePresetId || presets[0].id;
    if (targetId !== selectedPresetId) {
      setSelectedPresetId(targetId);
    }
    const found = presets.find((p) => p.id === targetId);
    if (found) {
      setPresetDraft(JSON.parse(JSON.stringify(found)));
    }
  }, [presets, selectedPresetId, activeSession?.presetId, activePresetId]);

  // Sync selected worldbook / card lorebook draft
  useEffect(() => {
    const cardKey = activeCard ? `card:${activeCard.id}` : "";
    if (!selectedWbKey) {
      if (cardKey && (activeCard?.lorebook?.length ?? 0) > 0) {
        setSelectedWbKey(cardKey);
      } else if (worldbooks.length > 0) {
        setSelectedWbKey(worldbooks[0].id);
      } else if (cardKey) {
        setSelectedWbKey(cardKey);
      }
      return;
    }
    if (selectedWbKey.startsWith("card:") && activeCard) {
      setWbDraft(null);
      const cloned: TheaterLorebookEntry[] = JSON.parse(JSON.stringify(activeCard.lorebook ?? []));
      setCardLoreDraft(cloned);
      if (!selectedEntryId || !cloned.some((e) => e.id === selectedEntryId)) {
        setSelectedEntryId(cloned[0]?.id ?? "");
      }
    } else {
      const wb = worldbooks.find((w) => w.id === selectedWbKey);
      if (wb) {
        const cloned: TheaterWorldbook = JSON.parse(JSON.stringify(wb));
        setWbDraft(cloned);
        if (!selectedEntryId || !cloned.entries.some((e) => e.id === selectedEntryId)) {
          setSelectedEntryId(cloned.entries[0]?.id ?? "");
        }
      } else if (worldbooks.length > 0) {
        setSelectedWbKey(worldbooks[0].id);
      } else if (cardKey) {
        setSelectedWbKey(cardKey);
      } else {
        setWbDraft(null);
      }
    }
  }, [selectedWbKey, worldbooks, activeCard]);

  const showFlash = (msg: string) => {
    setNotice(msg);
    window.setTimeout(() => {
      setNotice((prev) => (prev === msg ? null : prev));
    }, 4200);
  };

  // ── Preset Actions ──────────────────────────────────────────────────

  const handleSavePreset = async () => {
    if (!presetDraft) return;
    setBusy(true);
    try {
      const saved = await theaterApi.savePreset(presetDraft);
      setSelectedPresetId(saved.id);
      await reloadAll();
      showFlash(`已保存卷轴预设「${saved.name}」`);
    } catch (err) {
      showFlash(`保存预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleCreatePreset = () => {
    const base = presetDraft ?? presets[0];
    const cloned: TheaterPreset = base
      ? {
          ...JSON.parse(JSON.stringify(base)),
          id: "",
          name: `${base.name} · 副本`,
          builtin: false,
          description: "自定义剧场叙事卷轴预设",
        }
      : {
          id: "",
          name: "新建叙事预设",
          description: "自定义剧场叙事卷轴预设",
          builtin: false,
          outputMode: "direct_narrative",
          roleMerge: "merge_consecutive",
          prefillMode: "disabled",
          assistantPrefill: "",
          sampling: {
            temperature: 0.9,
            topP: 0.95,
            maxTokens: 1800,
            contextBudgetChars: 24000,
            stop: [],
          },
          lorebookMaxEntries: 12,
          lorebookMaxChars: 4800,
          lorebookSemanticThreshold: 0.42,
          lorebookRecursiveDepth: 2,
          prompts: [],
          regexScripts: [],
          updatedAt: "",
        };
    setBusy(true);
    theaterApi
      .savePreset(cloned)
      .then(async (saved) => {
        setSelectedPresetId(saved.id);
        await reloadAll();
        showFlash(`已新建预设「${saved.name}」`);
      })
      .catch((err) => showFlash(`新建预设失败：${String(err)}`))
      .finally(() => setBusy(false));
  };

  const handleDeletePreset = async (id: string) => {
    setBusy(true);
    try {
      await theaterApi.deletePreset(id);
      setSelectedPresetId("");
      await reloadAll();
      showFlash("已删除该预设");
    } catch (err) {
      showFlash(`删除失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleImportPresetFile = async (file: File) => {
    setBusy(true);
    try {
      const text = await file.text();
      const baseName = file.name.replace(/\.json$/i, "");
      const imported = await theaterApi.importPreset(text, baseName);
      setSelectedPresetId(imported.id);
      await reloadAll();
      showFlash(`已导入酒馆预设「${imported.name}」（共 ${imported.prompts.length} 个槽位）`);
    } catch (err) {
      showFlash(`导入预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSetGlobalPreset = async (id: string) => {
    setBusy(true);
    try {
      await theaterApi.setActivePreset(id);
      await reloadAll();
      showFlash("已设为全局默认剧场预设");
    } catch (err) {
      showFlash(`设置失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleBindSessionPreset = async (id: string) => {
    if (!activeSession) return;
    setBusy(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, { presetId: id });
      onSessionUpdated?.(updated);
      await reloadAll();
      showFlash("已为当前篇章切换叙事预设");
    } catch (err) {
      showFlash(`切换预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const updatePromptBlock = (blockId: string, patch: Partial<TheaterPromptBlock>) => {
    setPresetDraft((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        prompts: prev.prompts.map((b) => (b.id === blockId ? { ...b, ...patch } : b)),
      };
    });
  };

  const movePromptBlock = (idx: number, delta: -1 | 1) => {
    setPresetDraft((prev) => {
      if (!prev) return prev;
      const nextIdx = idx + delta;
      if (nextIdx < 0 || nextIdx >= prev.prompts.length) return prev;
      const copy = [...prev.prompts];
      const [item] = copy.splice(idx, 1);
      copy.splice(nextIdx, 0, item);
      return { ...prev, prompts: copy };
    });
  };

  const addPromptBlock = (kind: "relative" | "depth0") => {
    const newId = makeClientId("blk");
    const block: TheaterPromptBlock =
      kind === "depth0"
        ? {
            id: newId,
            name: "自定义尾部约束 (@D0)",
            identifier: `custom_${newId}`,
            role: "system",
            content: "",
            enabled: true,
            marker: false,
            injectionPosition: "in_chat",
            injectionDepth: 0,
            injectionOrder: 110,
          }
        : {
            id: newId,
            name: "自定义系统槽位",
            identifier: `custom_${newId}`,
            role: "system",
            content: "",
            enabled: true,
            marker: false,
            injectionPosition: "relative",
            injectionDepth: 0,
            injectionOrder: 50,
          };
    setPresetDraft((prev) => (prev ? { ...prev, prompts: [...prev.prompts, block] } : prev));
    setExpandedBlockId(newId);
  };

  const deletePromptBlock = (blockId: string) => {
    setPresetDraft((prev) =>
      prev ? { ...prev, prompts: prev.prompts.filter((b) => b.id !== blockId) } : prev,
    );
  };

  // ── Worldbook Actions ───────────────────────────────────────────────

  const isEditingCardLore = selectedWbKey.startsWith("card:") && Boolean(activeCard);
  const currentEntries = isEditingCardLore ? cardLoreDraft : (wbDraft?.entries ?? []);
  const activeEntry = currentEntries.find((e) => e.id === selectedEntryId) ?? null;

  const updateActiveEntry = (patch: Partial<TheaterLorebookEntry>) => {
    if (!selectedEntryId) return;
    if (isEditingCardLore) {
      setCardLoreDraft((prev) =>
        prev.map((e) => (e.id === selectedEntryId ? { ...e, ...patch } : e)),
      );
    } else {
      setWbDraft((prev) =>
        prev
          ? {
              ...prev,
              entries: prev.entries.map((e) => (e.id === selectedEntryId ? { ...e, ...patch } : e)),
            }
          : prev,
      );
    }
  };

  const addLoreEntry = () => {
    const entry: TheaterLorebookEntry = {
      id: makeClientId("lore"),
      name: "新词条",
      keys: [],
      secondaryKeys: [],
      content: "",
      priority: 10,
      order: 100,
      position: "after_char",
      depth: 4,
      role: "system",
      enabled: true,
      constant: false,
      selective: false,
      useRegex: false,
      recursive: true,
      preventRecursion: false,
      caseSensitive: false,
      matchWholeWords: false,
      scanDepth: null,
    };
    if (isEditingCardLore) {
      setCardLoreDraft((prev) => [...prev, entry]);
    } else {
      setWbDraft((prev) => (prev ? { ...prev, entries: [...prev.entries, entry] } : prev));
    }
    setSelectedEntryId(entry.id);
  };

  const deleteLoreEntry = (entryId: string) => {
    if (isEditingCardLore) {
      setCardLoreDraft((prev) => prev.filter((e) => e.id !== entryId));
    } else {
      setWbDraft((prev) =>
        prev ? { ...prev, entries: prev.entries.filter((e) => e.id !== entryId) } : prev,
      );
    }
    if (selectedEntryId === entryId) {
      setSelectedEntryId("");
    }
  };

  const handleSaveWorldbook = async () => {
    setBusy(true);
    try {
      if (isEditingCardLore && activeCard) {
        await theaterApi.updateCardLorebook(activeCard.id, cardLoreDraft);
        await reloadAll();
        showFlash(`已保存「${activeCard.name}」卡片内嵌世界书（${cardLoreDraft.length} 条）`);
      } else if (wbDraft) {
        const saved = await theaterApi.saveWorldbook(wbDraft);
        setSelectedWbKey(saved.id);
        await reloadAll();
        showFlash(`已保存世界书「${saved.name}」（${saved.entries.length} 条）`);
      }
    } catch (err) {
      showFlash(`保存世界书失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleCreateWorldbook = async () => {
    setBusy(true);
    try {
      const saved = await theaterApi.saveWorldbook({
        id: "",
        name: "新编世界书典籍",
        description: "自定义世界观与词条设定",
        enabledGlobally: false,
        useSemantic: true,
        scanDepth: 8,
        maxEntries: 12,
        maxChars: 4800,
        entries: [],
        updatedAt: "",
      });
      setSelectedWbKey(saved.id);
      await reloadAll();
      showFlash(`已创建世界书「${saved.name}」`);
    } catch (err) {
      showFlash(`创建失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleImportWorldbookFile = async (file: File) => {
    setBusy(true);
    try {
      const text = await file.text();
      const baseName = file.name.replace(/\.json$/i, "");
      const imported = await theaterApi.importWorldbook(text, baseName);
      setSelectedWbKey(imported.id);
      await reloadAll();
      showFlash(`已导入世界书「${imported.name}」（共 ${imported.entries.length} 条词条）`);
    } catch (err) {
      showFlash(`导入世界书失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleExportWorldbook = async (wbId: string, name: string) => {
    try {
      const { contentJson } = await theaterApi.exportWorldbook(wbId);
      const blob = new Blob([contentJson], { type: "application/json;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${name || "worldbook"}.json`;
      a.click();
      URL.revokeObjectURL(url);
      showFlash(`已导出世界书 JSON：「${name}」`);
    } catch (err) {
      showFlash(`导出失败：${String(err)}`);
    }
  };

  const handleDeleteWorldbook = async (wbId: string) => {
    setBusy(true);
    try {
      await theaterApi.deleteWorldbook(wbId);
      setSelectedWbKey("");
      await reloadAll();
      showFlash("已删除世界书");
    } catch (err) {
      showFlash(`删除失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleToggleSessionWorldbook = async (wbId: string) => {
    if (!activeSession) return;
    const current = new Set(activeSession.worldbookIds ?? []);
    if (current.has(wbId)) {
      current.delete(wbId);
    } else {
      current.add(wbId);
    }
    setBusy(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        worldbookIds: Array.from(current),
      });
      onSessionUpdated?.(updated);
      await reloadAll();
    } catch (err) {
      showFlash(`更新挂载失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleTestWorldbook = async () => {
    if (!selectedWbKey || !wbTestInput.trim()) return;
    setBusy(true);
    try {
      const hits = await theaterApi.testWorldbook(selectedWbKey, wbTestInput.trim());
      setWbTestHits(hits);
    } catch (err) {
      showFlash(`测试触发失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  // ── Regex Actions ───────────────────────────────────────────────────

  const currentRegexList =
    regexScope === "card" && activeCard ? (activeCard.regexScripts ?? []) : globalRegexScripts;

  const handleSaveRegex = async () => {
    if (!editingRegex) return;
    setBusy(true);
    try {
      if (regexScope === "card" && activeCard) {
        const list = [...(activeCard.regexScripts ?? [])];
        const idx = list.findIndex((r) => r.id === editingRegex.id);
        const withId = editingRegex.id ? editingRegex : { ...editingRegex, id: makeClientId("rx") };
        if (idx >= 0) list[idx] = withId;
        else list.push(withId);
        await theaterApi.updateCardRegex(activeCard.id, list);
      } else {
        await theaterApi.saveRegexScript(editingRegex);
      }
      await reloadAll();
      setEditingRegex(null);
      showFlash(`已保存正则脚本「${editingRegex.name || "未命名"}」`);
    } catch (err) {
      showFlash(`保存正则失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteRegex = async (scriptId: string) => {
    setBusy(true);
    try {
      if (regexScope === "card" && activeCard) {
        const next = (activeCard.regexScripts ?? []).filter((r) => r.id !== scriptId);
        await theaterApi.updateCardRegex(activeCard.id, next);
      } else {
        await theaterApi.deleteRegexScript(scriptId);
      }
      await reloadAll();
      if (editingRegex?.id === scriptId) setEditingRegex(null);
      showFlash("已删除正则脚本");
    } catch (err) {
      showFlash(`删除正则失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleRunPromptPreview = async () => {
    if (!activeSession) return;
    setBusy(true);
    try {
      const trace = await theaterApi.previewPrompt(
        activeSession.id,
        previewInput.trim() || "（预览当前上下文拼装）",
      );
      setPreviewTrace(trace);
    } catch (err) {
      showFlash(`拼装预览失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const toggleRegexPlacement = (p: TheaterRegexPlacement) => {
    setEditingRegex((prev) => {
      if (!prev) return prev;
      const has = prev.placement.includes(p);
      const next = has ? prev.placement.filter((x) => x !== p) : [...prev.placement, p];
      return { ...prev, placement: next.length > 0 ? next : ["ai_output"] };
    });
  };

  // Shared sunlit parchment styling tokens
  const surfaceBg = embeddedInSettings
    ? "bg-[#FAF4E8]/85 border-[#D6C5A7]"
    : "bg-[#F9F2E4] border-[#D7C4A3]";
  const cardBg = "bg-[#FBF6EC] border border-[#DFCFAE] rounded-[10px]";
  const inputCls =
    "w-full rounded-[7px] border border-[#D4C2A2] bg-[#FFFDF8] px-2.5 py-1.5 text-[12.5px] text-[#2F2418] placeholder-[#9B886C] focus:border-[#9E3C3C] focus:outline-none";
  const btnPrimary =
    "inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-[7px] border border-[#8E3535] bg-[#8E3535] px-3 py-1.5 text-[12px] font-medium text-[#FDF8EE] transition-colors hover:bg-[#7A2A2A] disabled:opacity-50";
  const btnInk =
    "inline-flex items-center justify-center gap-1 whitespace-nowrap rounded-[7px] border border-[#D2BE9B] bg-[#F5EBDA] px-2.5 py-1.5 text-[12px] text-[#4C3B28] transition-colors hover:border-[#A8895C] hover:bg-[#EFE0C7] disabled:opacity-50";
  const checkCls = "h-3.5 w-3.5 cursor-pointer accent-[#8E3535]";

  return (
    <div
      className={`flex h-full min-h-0 flex-col overflow-hidden rounded-[12px] border text-[#2F2418] ${surfaceBg}`}
      style={{
        fontFamily: '"LXGW WenKai", "Noto Serif SC", Georgia, serif',
        colorScheme: "light",
      }}
    >
      {/* Hidden file pickers for SillyTavern JSON import */}
      <input
        ref={presetImportRef}
        type="file"
        accept=".json,application/json"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void handleImportPresetFile(f);
          e.target.value = "";
        }}
      />
      <input
        ref={wbImportRef}
        type="file"
        accept=".json,application/json"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void handleImportWorldbookFile(f);
          e.target.value = "";
        }}
      />

      {/* Codex Ledger Header */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#DCCAA8] bg-[#F3E8D3]/80 px-4 py-2.5">
        <div className="flex items-center gap-4">
          <div className="flex items-baseline gap-2">
            <span className="text-[15px] font-semibold tracking-[0.06em] text-[#2B2015]">
              藏书阁
            </span>
            <span className="text-[11px] tracking-[0.12em] text-[#8E7858]">
              典籍卷轴 · 预设 / 世界书 / 正则 / 墨韵
            </span>
          </div>

          <nav className="flex items-center gap-1 text-[12.5px]">
            {(
              [
                ["presets", `叙事预设 (${presets.length})`],
                ["worldbooks", `世界书 (${worldbooks.length})`],
                ["regex", `正则脚本 (${globalRegexScripts.length})`],
                ["typography", "墨韵排版"],
                ...(activeSession ? [["inspector", "拼装透视"] as const] : []),
              ] as const
            ).map(([key, label]) => {
              const active = section === key;
              return (
                <button
                  key={key}
                  type="button"
                  onClick={() => setSection(key)}
                  className={`border-b-2 px-2.5 py-1 transition-colors ${
                    active
                      ? "border-[#8E3535] font-medium text-[#7F2A2A]"
                      : "border-transparent text-[#6A5740] hover:text-[#2F2418]"
                  }`}
                >
                  {label}
                </button>
              );
            })}
          </nav>
        </div>

        <div className="flex items-center gap-2">
          {notice && (
            <span className="rounded-[6px] border border-[#D4B98C] bg-[#FDF6E7] px-2.5 py-0.5 text-[11.5px] text-[#7A3528]">
              {notice}
            </span>
          )}
          {onClose && (
            <button type="button" onClick={onClose} className={btnInk}>
              返回正页
            </button>
          )}
        </div>
      </div>

      {/* ── SECTION 1: PRESETS & PROMPT STACK ──────────────────────────── */}
      {section === "presets" && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-hidden p-3.5 md:grid-cols-[240px_minmax(0,1fr)]">
          {/* Left preset index */}
          <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
            <div className="mb-2 flex items-center gap-1.5">
              <button type="button" onClick={handleCreatePreset} disabled={busy} className={`${btnInk} flex-1`}>
                + 新建
              </button>
              <button
                type="button"
                onClick={() => presetImportRef.current?.click()}
                disabled={busy}
                className={`${btnPrimary} flex-1`}
              >
                导入 JSON
              </button>
            </div>

            <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-0.5">
              {presets.map((p) => {
                const selected = p.id === selectedPresetId;
                const isGlobal = p.id === activePresetId;
                const isSession = activeSession?.presetId === p.id;
                return (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => setSelectedPresetId(p.id)}
                    className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors ${
                      selected
                        ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                        : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1">
                      <span className="truncate text-[12.5px] font-medium text-[#2C2116]">
                        {p.name}
                      </span>
                      <span className="shrink-0 text-[10px] text-[#8E7758]">
                        {p.outputMode === "direct_narrative" ? "直出" : "NDJSON"}
                      </span>
                    </div>
                    <div className="mt-1 flex flex-wrap gap-1 text-[10px]">
                      {p.builtin && (
                        <span className="rounded bg-[#EAE0CE] px-1.5 py-0.5 text-[#5D4B34]">
                          内置
                        </span>
                      )}
                      {isGlobal && (
                        <span className="rounded bg-[#E5EAF5] px-1.5 py-0.5 text-[#334A78]">
                          全局默认
                        </span>
                      )}
                      {isSession && (
                        <span className="rounded bg-[#F6E1DD] px-1.5 py-0.5 text-[#8E3535]">
                          当前篇章
                        </span>
                      )}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Right preset editor */}
          {presetDraft ? (
            <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
              <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-3.5">
                {/* Basic metadata & mode */}
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div>
                    <label className="mb-1 block text-[11.5px] text-[#6D5A42]">预设名称</label>
                    <input
                      className={inputCls}
                      value={presetDraft.name}
                      onChange={(e) => setPresetDraft({ ...presetDraft, name: e.target.value })}
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-[11.5px] text-[#6D5A42]">演出输出协议</label>
                    <select
                      className={inputCls}
                      value={presetDraft.outputMode}
                      onChange={(e) =>
                        setPresetDraft({
                          ...presetDraft,
                          outputMode: e.target.value as TheaterOutputProtocolMode,
                        })
                      }
                    >
                      <option value="direct_narrative">叙事直出 + 尾部舞台标签（推荐酒馆卡）</option>
                      <option value="director_ndjson">视觉小说导演（严格 NDJSON 多节拍）</option>
                    </select>
                  </div>
                  <div>
                    <label className="mb-1 block text-[11.5px] text-[#6D5A42]">消息角色合并策略</label>
                    <select
                      className={inputCls}
                      value={presetDraft.roleMerge}
                      onChange={(e) =>
                        setPresetDraft({
                          ...presetDraft,
                          roleMerge: e.target.value as TheaterRoleMergeStrategy,
                        })
                      }
                    >
                      <option value="merge_consecutive">合并相邻同角色（兼容性最佳）</option>
                      <option value="native">保持原生分块（不合并）</option>
                      <option value="strict_alternating">严格交替（非首条 system 转 user 注释）</option>
                    </select>
                  </div>
                  <div>
                    <label className="mb-1 block text-[11.5px] text-[#6D5A42]">末尾预填 (Assistant Prefill)</label>
                    <select
                      className={inputCls}
                      value={presetDraft.prefillMode}
                      onChange={(e) =>
                        setPresetDraft({
                          ...presetDraft,
                          prefillMode: e.target.value as TheaterPrefillMode,
                        })
                      }
                    >
                      <option value="disabled">关闭预填</option>
                      <option value="assistant_message">末尾追加 Assistant 预填消息</option>
                      <option value="fallback_user_hint">兼容模式：转为尾部续写引导</option>
                    </select>
                  </div>
                </div>

                {presetDraft.prefillMode !== "disabled" && (
                  <div>
                    <label className="mb-1 block text-[11.5px] text-[#6D5A42]">
                      预填内容（支持 {"{{char}}"} / {"{{user}}"} 等 CBS 宏）
                    </label>
                    <textarea
                      rows={2}
                      className={inputCls}
                      placeholder="例如：在微凉的暮色里，"
                      value={presetDraft.assistantPrefill}
                      onChange={(e) =>
                        setPresetDraft({ ...presetDraft, assistantPrefill: e.target.value })
                      }
                    />
                  </div>
                )}

                {/* Sampling & Lorebook budgets */}
                <div className="rounded-[8px] border border-[#E5D7BC] bg-[#F7EFE0]/70 p-2.5">
                  <div className="mb-2 text-[11.5px] font-medium text-[#5A4731]">
                    采样参数与上下文 / 世界书预算
                  </div>
                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                    <div>
                      <label className="text-[10.5px] text-[#7A664C]">Temperature</label>
                      <input
                        type="number"
                        step="0.05"
                        min="0"
                        max="2"
                        className={inputCls}
                        value={presetDraft.sampling.temperature ?? ""}
                        onChange={(e) =>
                          setPresetDraft({
                            ...presetDraft,
                            sampling: {
                              ...presetDraft.sampling,
                              temperature: e.target.value === "" ? null : Number(e.target.value),
                            },
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[10.5px] text-[#7A664C]">Top-P</label>
                      <input
                        type="number"
                        step="0.02"
                        min="0"
                        max="1"
                        className={inputCls}
                        value={presetDraft.sampling.topP ?? ""}
                        onChange={(e) =>
                          setPresetDraft({
                            ...presetDraft,
                            sampling: {
                              ...presetDraft.sampling,
                              topP: e.target.value === "" ? null : Number(e.target.value),
                            },
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[10.5px] text-[#7A664C]">Max Tokens</label>
                      <input
                        type="number"
                        step="100"
                        min="128"
                        className={inputCls}
                        value={presetDraft.sampling.maxTokens ?? ""}
                        onChange={(e) =>
                          setPresetDraft({
                            ...presetDraft,
                            sampling: {
                              ...presetDraft.sampling,
                              maxTokens: e.target.value === "" ? null : Number(e.target.value),
                            },
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[10.5px] text-[#7A664C]">上下文字符预算</label>
                      <input
                        type="number"
                        step="2000"
                        min="4000"
                        className={inputCls}
                        value={presetDraft.sampling.contextBudgetChars}
                        onChange={(e) =>
                          setPresetDraft({
                            ...presetDraft,
                            sampling: {
                              ...presetDraft.sampling,
                              contextBudgetChars: Math.max(4000, Number(e.target.value) || 24000),
                            },
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[10.5px] text-[#7A664C]">Freq Penalty</label>
                      <input
                        type="number"
                        step="0.05"
                        min="-2"
                        max="2"
                        className={inputCls}
                        value={presetDraft.sampling.frequencyPenalty ?? ""}
                        onChange={(e) =>
                          setPresetDraft({
                            ...presetDraft,
                            sampling: {
                              ...presetDraft.sampling,
                              frequencyPenalty:
                                e.target.value === "" ? null : Number(e.target.value),
                            },
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[10.5px] text-[#7A664C]">Pres Penalty</label>
                      <input
                        type="number"
                        step="0.05"
                        min="-2"
                        max="2"
                        className={inputCls}
                        value={presetDraft.sampling.presencePenalty ?? ""}
                        onChange={(e) =>
                          setPresetDraft({
                            ...presetDraft,
                            sampling: {
                              ...presetDraft.sampling,
                              presencePenalty:
                                e.target.value === "" ? null : Number(e.target.value),
                            },
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[10.5px] text-[#7A664C]">世界书条数上限</label>
                      <input
                        type="number"
                        min="1"
                        max="60"
                        className={inputCls}
                        value={presetDraft.lorebookMaxEntries}
                        onChange={(e) =>
                          setPresetDraft({
                            ...presetDraft,
                            lorebookMaxEntries: Math.max(1, Number(e.target.value) || 12),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[10.5px] text-[#7A664C]">世界书字数上限 / 递归层</label>
                      <div className="flex gap-1">
                        <input
                          type="number"
                          step="400"
                          min="400"
                          className={inputCls}
                          value={presetDraft.lorebookMaxChars}
                          onChange={(e) =>
                            setPresetDraft({
                              ...presetDraft,
                              lorebookMaxChars: Math.max(400, Number(e.target.value) || 4800),
                            })
                          }
                        />
                        <input
                          type="number"
                          min="0"
                          max="4"
                          className={`${inputCls} w-14`}
                          title="递归触发深度"
                          value={presetDraft.lorebookRecursiveDepth}
                          onChange={(e) =>
                            setPresetDraft({
                              ...presetDraft,
                              lorebookRecursiveDepth: Math.max(0, Math.min(4, Number(e.target.value) || 0)),
                            })
                          }
                        />
                      </div>
                    </div>
                  </div>
                </div>

                {/* Prompt Stack */}
                <div>
                  <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                    <div>
                      <span className="text-[12.5px] font-medium text-[#3A2C1D]">
                        提示词槽位编排栈（支持相对排序与 @D 深度注入）
                      </span>
                      <span className="ml-2 text-[11px] text-[#8B7658]">
                        共 {presetDraft.prompts.length} 个槽位
                      </span>
                    </div>
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => addPromptBlock("relative")}
                        className={btnInk}
                      >
                        + 系统槽位
                      </button>
                      <button
                        type="button"
                        onClick={() => addPromptBlock("depth0")}
                        className={btnInk}
                      >
                        + 深度注入 (@D0)
                      </button>
                    </div>
                  </div>

                  <div className="space-y-1.5">
                    {presetDraft.prompts.map((blk, idx) => {
                      const expanded = expandedBlockId === blk.id;
                      return (
                        <div
                          key={blk.id}
                          className={`rounded-[8px] border transition-colors ${
                            blk.enabled
                              ? "border-[#DFCEAE] bg-[#FFFDF8]"
                              : "border-[#EAE0CC] bg-[#F6EFE2]/60 opacity-70"
                          }`}
                        >
                          <div className="flex items-center gap-2 px-2.5 py-1.5">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={blk.enabled}
                              onChange={(e) =>
                                updatePromptBlock(blk.id, { enabled: e.target.checked })
                              }
                            />
                            <span
                              className={`rounded px-1.5 py-0.5 font-mono text-[10px] ${
                                blk.role === "assistant"
                                  ? "bg-[#F5E0DC] text-[#8A3030]"
                                  : blk.role === "user"
                                    ? "bg-[#F2E7D0] text-[#7A5726]"
                                    : "bg-[#E4EAF5] text-[#354C77]"
                              }`}
                            >
                              {ROLE_LABEL[blk.role]}
                            </span>
                            <button
                              type="button"
                              onClick={() => setExpandedBlockId(expanded ? null : blk.id)}
                              className="min-w-0 flex-1 truncate text-left text-[12.5px] font-medium text-[#2F2418]"
                            >
                              {blk.name}
                            </button>
                            {blk.marker && (
                              <span className="rounded bg-[#EFE4CF] px-1.5 py-0.5 text-[10px] text-[#705B3E]">
                                动态锚点
                              </span>
                            )}
                            {blk.injectionPosition === "in_chat" && (
                              <span className="rounded bg-[#F6E2DD] px-1.5 py-0.5 font-mono text-[10px] text-[#8E3535]">
                                @D{blk.injectionDepth}
                              </span>
                            )}
                            <div className="flex items-center gap-0.5 text-[11px]">
                              <button
                                type="button"
                                onClick={() => movePromptBlock(idx, -1)}
                                disabled={idx === 0}
                                className="rounded px-1.5 py-0.5 text-[#6D5A42] hover:bg-[#EFE2CA] disabled:opacity-30"
                                title="上移"
                              >
                                ↑
                              </button>
                              <button
                                type="button"
                                onClick={() => movePromptBlock(idx, 1)}
                                disabled={idx === presetDraft.prompts.length - 1}
                                className="rounded px-1.5 py-0.5 text-[#6D5A42] hover:bg-[#EFE2CA] disabled:opacity-30"
                                title="下移"
                              >
                                ↓
                              </button>
                              <button
                                type="button"
                                onClick={() => setExpandedBlockId(expanded ? null : blk.id)}
                                className="rounded px-1.5 py-0.5 text-[#6D5A42] hover:bg-[#EFE2CA]"
                              >
                                {expanded ? "收起" : "编辑"}
                              </button>
                              {!blk.marker && (
                                <button
                                  type="button"
                                  onClick={() => deletePromptBlock(blk.id)}
                                  className="rounded px-1.5 py-0.5 text-[#9B3B3B] hover:bg-[#F5E0DC]"
                                  title="删除槽位"
                                >
                                  ✕
                                </button>
                              )}
                            </div>
                          </div>

                          {expanded && (
                            <div className="space-y-2 border-t border-[#ECE0C8] bg-[#FAF4E8]/70 p-2.5">
                              <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                                <div className="col-span-2">
                                  <label className="text-[10.5px] text-[#7A664C]">槽位名称</label>
                                  <input
                                    className={inputCls}
                                    value={blk.name}
                                    onChange={(e) =>
                                      updatePromptBlock(blk.id, { name: e.target.value })
                                    }
                                  />
                                </div>
                                <div>
                                  <label className="text-[10.5px] text-[#7A664C]">角色 (Role)</label>
                                  <select
                                    className={inputCls}
                                    value={blk.role}
                                    onChange={(e) =>
                                      updatePromptBlock(blk.id, {
                                        role: e.target.value as TheaterPromptRole,
                                      })
                                    }
                                  >
                                    <option value="system">system</option>
                                    <option value="user">user</option>
                                    <option value="assistant">assistant</option>
                                  </select>
                                </div>
                                <div>
                                  <label className="text-[10.5px] text-[#7A664C]">注入方式</label>
                                  <select
                                    className={inputCls}
                                    value={blk.injectionPosition}
                                    onChange={(e) =>
                                      updatePromptBlock(blk.id, {
                                        injectionPosition: e.target
                                          .value as TheaterInjectionPosition,
                                      })
                                    }
                                  >
                                    <option value="relative">相对顺序</option>
                                    <option value="in_chat">对话内深度 (@D)</option>
                                  </select>
                                </div>
                              </div>

                              {blk.injectionPosition === "in_chat" && (
                                <div className="grid grid-cols-2 gap-2 sm:w-1/2">
                                  <div>
                                    <label className="text-[10.5px] text-[#7A664C]">
                                      深度 Depth（0 = 紧跟最新输入后）
                                    </label>
                                    <input
                                      type="number"
                                      min="0"
                                      max="32"
                                      className={inputCls}
                                      value={blk.injectionDepth}
                                      onChange={(e) =>
                                        updatePromptBlock(blk.id, {
                                          injectionDepth: Math.max(0, Number(e.target.value) || 0),
                                        })
                                      }
                                    />
                                  </div>
                                  <div>
                                    <label className="text-[10.5px] text-[#7A664C]">同深度排序 Order</label>
                                    <input
                                      type="number"
                                      className={inputCls}
                                      value={blk.injectionOrder}
                                      onChange={(e) =>
                                        updatePromptBlock(blk.id, {
                                          injectionOrder: Number(e.target.value) || 100,
                                        })
                                      }
                                    />
                                  </div>
                                </div>
                              )}

                              {(!blk.marker || blk.identifier === "postHistory") && (
                                <div>
                                  <label className="text-[10.5px] text-[#7A664C]">
                                    槽位文本（支持 {"{{char}}"}、{"{{user}}"}、{"{{setvar::k::v}}"}、{"{{getvar::k}}"}）
                                  </label>
                                  <textarea
                                    rows={8}
                                    className={`${inputCls} min-h-[160px] resize-y leading-relaxed`}
                                    placeholder="输入该槽位的系统提示词、文风要求或后置约束……"
                                    value={blk.content}
                                    onChange={(e) =>
                                      updatePromptBlock(blk.id, { content: e.target.value })
                                    }
                                  />
                                </div>
                              )}
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              </div>

              {/* Sticky preset action bar */}
              <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E1D2B4] bg-[#F4E9D6]/90 px-3.5 py-2">
                <div className="flex flex-wrap items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => handleSetGlobalPreset(presetDraft.id)}
                    disabled={busy || !presetDraft.id || presetDraft.id === activePresetId}
                    className={btnInk}
                  >
                    设为全局默认
                  </button>
                  {activeSession && (
                    <button
                      type="button"
                      onClick={() => handleBindSessionPreset(presetDraft.id)}
                      disabled={busy || !presetDraft.id || activeSession.presetId === presetDraft.id}
                      className={btnInk}
                    >
                      应用于当前篇章
                    </button>
                  )}
                  {!presetDraft.builtin && (
                    <button
                      type="button"
                      onClick={() => handleDeletePreset(presetDraft.id)}
                      disabled={busy}
                      className="rounded-[7px] border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1.5 text-[12px] text-[#9A3535] hover:bg-[#F5E0DC]"
                    >
                      删除预设
                    </button>
                  )}
                </div>
                <button
                  type="button"
                  onClick={handleSavePreset}
                  disabled={busy}
                  className={btnPrimary}
                >
                  保存卷轴修改
                </button>
              </div>
            </div>
          ) : (
            <div className={`${cardBg} flex items-center justify-center p-6 text-[13px] text-[#7D6A50]`}>
              请选择或导入一份叙事预设
            </div>
          )}
        </div>
      )}

      {/* ── SECTION 2: WORLDBOOKS (LOREBOOK) ───────────────────────────── */}
      {section === "worldbooks" && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-hidden p-3.5 md:grid-cols-[240px_minmax(0,1fr)]">
          {/* Left worldbook shelf */}
          <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
            <div className="mb-2 flex items-center gap-1.5">
              <button type="button" onClick={handleCreateWorldbook} disabled={busy} className={`${btnInk} flex-1`}>
                + 新建
              </button>
              <button
                type="button"
                onClick={() => wbImportRef.current?.click()}
                disabled={busy}
                className={`${btnPrimary} flex-1`}
              >
                导入 JSON
              </button>
            </div>

            <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-0.5">
              {activeCard && (
                <button
                  type="button"
                  onClick={() => setSelectedWbKey(`card:${activeCard.id}`)}
                  className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors ${
                    selectedWbKey === `card:${activeCard.id}`
                      ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                      : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                  }`}
                >
                  <div className="truncate text-[12.5px] font-medium text-[#2C2116]">
                    {activeCard.name} · 内嵌世界书
                  </div>
                  <div className="mt-0.5 flex items-center justify-between text-[10.5px] text-[#836F54]">
                    <span>随角色卡自动激活</span>
                    <span>{activeCard.lorebook.length} 条</span>
                  </div>
                </button>
              )}

              {worldbooks.map((wb) => {
                const selected = selectedWbKey === wb.id;
                const mounted = Boolean(activeSession?.worldbookIds?.includes(wb.id));
                return (
                  <div
                    key={wb.id}
                    className={`rounded-[8px] border px-2.5 py-2 transition-colors ${
                      selected
                        ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                        : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => setSelectedWbKey(wb.id)}
                      className="w-full text-left"
                    >
                      <div className="flex items-center justify-between gap-1">
                        <span className="truncate text-[12.5px] font-medium text-[#2C2116]">
                          {wb.name}
                        </span>
                        <span className="shrink-0 text-[10.5px] text-[#8A7557]">
                          {wb.entries.length} 条
                        </span>
                      </div>
                    </button>
                    <div className="mt-1.5 flex flex-wrap items-center justify-between gap-1 text-[10.5px]">
                      <div className="flex items-center gap-1">
                        {wb.enabledGlobally && (
                          <span className="rounded bg-[#E5EAF5] px-1.5 py-0.5 text-[#334A78]">
                            全局激活
                          </span>
                        )}
                        {wb.useSemantic && (
                          <span className="rounded bg-[#EEE4D1] px-1.5 py-0.5 text-[#665239]">
                            语义召回
                          </span>
                        )}
                      </div>
                      {activeSession && !wb.enabledGlobally && (
                        <label className="inline-flex cursor-pointer items-center gap-1 text-[#7D2F2F]">
                          <input
                            type="checkbox"
                            className={checkCls}
                            checked={mounted}
                            onChange={() => void handleToggleSessionWorldbook(wb.id)}
                          />
                          本场挂载
                        </label>
                      )}
                    </div>
                  </div>
                );
              })}

              {worldbooks.length === 0 && !activeCard && (
                <div className="rounded-[8px] border border-dashed border-[#D8C7A8] p-3 text-center text-[12px] text-[#8B7659]">
                  尚未添加独立世界书，可点击上方新建或导入 SillyTavern JSON。
                </div>
              )}
            </div>
          </div>

          {/* Right worldbook + entries editor */}
          {wbDraft || isEditingCardLore ? (
            <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
              {/* Worldbook top config bar */}
              <div className="space-y-2 border-b border-[#E4D5B8] bg-[#F7EFE0]/70 p-3">
                {wbDraft ? (
                  <div className="flex flex-wrap items-center gap-2">
                    <input
                      className={`${inputCls} max-w-[240px] font-medium`}
                      value={wbDraft.name}
                      onChange={(e) => setWbDraft({ ...wbDraft, name: e.target.value })}
                      placeholder="世界书名称"
                    />
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[12px] text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={wbDraft.enabledGlobally}
                        onChange={(e) =>
                          setWbDraft({ ...wbDraft, enabledGlobally: e.target.checked })
                        }
                      />
                      全局常驻激活
                    </label>
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[12px] text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={wbDraft.useSemantic}
                        onChange={(e) =>
                          setWbDraft({ ...wbDraft, useSemantic: e.target.checked })
                        }
                      />
                      启用本地 E5 语义召回
                    </label>
                    <div className="ml-auto flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => void handleExportWorldbook(wbDraft.id, wbDraft.name)}
                        className={btnInk}
                      >
                        导出 JSON
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDeleteWorldbook(wbDraft.id)}
                        disabled={busy}
                        className="rounded-[7px] border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1.5 text-[12px] text-[#9A3535] hover:bg-[#F5E0DC]"
                      >
                        删除
                      </button>
                    </div>
                  </div>
                ) : (
                  <div className="text-[12.5px] font-medium text-[#3A2C1D]">
                    {activeCard?.name} · 卡片内嵌世界书（编辑后直接写回该角色卡）
                  </div>
                )}

                {/* Live Trigger Test Bar */}
                <div className="flex items-center gap-1.5">
                  <input
                    className={inputCls}
                    placeholder="输入一句测试台词，实时检测哪些世界书词条会被触发……"
                    value={wbTestInput}
                    onChange={(e) => setWbTestInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void handleTestWorldbook();
                    }}
                  />
                  <button
                    type="button"
                    onClick={() => void handleTestWorldbook()}
                    disabled={busy || !wbTestInput.trim()}
                    className={`${btnInk} shrink-0`}
                  >
                    测试触发
                  </button>
                </div>
                {wbTestHits && (
                  <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                    <span className="text-[#786348]">命中 {wbTestHits.length} 条：</span>
                    {wbTestHits.length === 0 ? (
                      <span className="text-[#9A8568]">无词条触发</span>
                    ) : (
                      wbTestHits.map((h) => (
                        <span
                          key={`${h.entryId}_${h.reason}`}
                          className="rounded border border-[#D4BD95] bg-[#FFFDF8] px-2 py-0.5 text-[#5A3428]"
                        >
                          {h.entryName} · {h.reason} · {POS_LABEL[h.position]}
                        </span>
                      ))
                    )}
                  </div>
                )}
              </div>

              {/* Dual-pane entries list + entry editor */}
              <div className="grid min-h-0 flex-1 grid-cols-1 overflow-hidden lg:grid-cols-[220px_minmax(0,1fr)]">
                <div className="flex min-h-0 flex-col border-b border-[#E5D7BC] p-2.5 lg:border-b-0 lg:border-r">
                  <button type="button" onClick={addLoreEntry} className={`${btnInk} mb-2 w-full`}>
                    + 新增词条
                  </button>
                  <div className="min-h-0 flex-1 space-y-1 overflow-y-auto pr-0.5">
                    {currentEntries.map((e) => {
                      const sel = e.id === selectedEntryId;
                      const firstLine = e.content
                        .split(/\r?\n/)
                        .map((l) => l.trim())
                        .find(Boolean) ?? "";
                      const displayTitle =
                        e.name && !/^lore_\d+$/.test(e.name.trim())
                          ? e.name
                          : e.keys[0] || firstLine || e.id;
                      const subline =
                        e.keys.length > 0
                          ? e.keys.join(", ")
                          : firstLine && firstLine !== displayTitle
                            ? firstLine
                            : `${e.content.length} 字`;
                      return (
                        <button
                          key={e.id}
                          type="button"
                          onClick={() => setSelectedEntryId(e.id)}
                          className={`w-full rounded-[7px] border px-2 py-1.5 text-left text-[12px] transition-colors ${
                            sel
                              ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                              : "border-[#E8DAC0] bg-[#FFFDF8] hover:border-[#C5AE86]"
                          } ${e.enabled === false ? "opacity-55" : ""}`}
                        >
                          <div className="flex items-center justify-between gap-1">
                            <span className="truncate font-medium text-[#2E2317]">
                              {displayTitle}
                            </span>
                            {e.constant && (
                              <span className="shrink-0 rounded bg-[#E6ECF6] px-1 text-[9.5px] text-[#334A78]">
                                常驻
                              </span>
                            )}
                          </div>
                          <div className="mt-0.5 truncate text-[10.5px] text-[#8B7658]">
                            {subline}
                          </div>
                        </button>
                      );
                    })}
                    {currentEntries.length === 0 && (
                      <div className="p-3 text-center text-[11.5px] text-[#8E795C]">
                        暂无词条，点击上方新增。
                      </div>
                    )}
                  </div>
                </div>

                {/* Selected Entry Editor — flex-1 fills full vertical height */}
                <div className="flex min-h-0 flex-col overflow-hidden p-3">
                  {activeEntry ? (
                    <div className="flex min-h-0 flex-1 flex-col gap-2.5">
                      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
                        <input
                          className={`${inputCls} max-w-[260px] font-medium`}
                          value={activeEntry.name ?? ""}
                          placeholder="词条标题 / 备注"
                          onChange={(e) => updateActiveEntry({ name: e.target.value })}
                        />
                        <div className="flex flex-wrap items-center gap-2.5 text-[11.5px] text-[#513F2B]">
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={activeEntry.enabled !== false}
                              onChange={(e) => updateActiveEntry({ enabled: e.target.checked })}
                            />
                            启用
                          </label>
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={Boolean(activeEntry.constant)}
                              onChange={(e) => updateActiveEntry({ constant: e.target.checked })}
                            />
                            常驻蓝灯
                          </label>
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={Boolean(activeEntry.selective)}
                              onChange={(e) => updateActiveEntry({ selective: e.target.checked })}
                            />
                            次级词过滤
                          </label>
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={Boolean(activeEntry.useRegex)}
                              onChange={(e) => updateActiveEntry({ useRegex: e.target.checked })}
                            />
                            正则键
                          </label>
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={Boolean(activeEntry.preventRecursion)}
                              onChange={(e) =>
                                updateActiveEntry({ preventRecursion: e.target.checked })
                              }
                            />
                            禁止递归
                          </label>
                          <button
                            type="button"
                            onClick={() => deleteLoreEntry(activeEntry.id)}
                            className="text-[11.5px] text-[#9A3535] hover:underline"
                          >
                            删除词条
                          </button>
                        </div>
                      </div>

                      <div className="grid shrink-0 grid-cols-1 gap-2 sm:grid-cols-2">
                        <div>
                          <label className="text-[10.5px] text-[#7A664C]">
                            主触发关键词（逗号分隔，支持 /regex/i）
                          </label>
                          <input
                            className={inputCls}
                            value={(activeEntry.keys ?? []).join(", ")}
                            onChange={(e) =>
                              updateActiveEntry({
                                keys: e.target.value
                                  .split(/[,，]/)
                                  .map((s) => s.trim())
                                  .filter(Boolean),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[10.5px] text-[#7A664C]">
                            次级关键词（勾选「次级词过滤」时需同时命中）
                          </label>
                          <input
                            className={inputCls}
                            value={(activeEntry.secondaryKeys ?? []).join(", ")}
                            onChange={(e) =>
                              updateActiveEntry({
                                secondaryKeys: e.target.value
                                  .split(/[,，]/)
                                  .map((s) => s.trim())
                                  .filter(Boolean),
                              })
                            }
                          />
                        </div>
                      </div>

                      <div className="grid shrink-0 grid-cols-2 gap-2 sm:grid-cols-5">
                        <div>
                          <label className="text-[10.5px] text-[#7A664C]">注入位置</label>
                          <select
                            className={inputCls}
                            value={activeEntry.position ?? "after_char"}
                            onChange={(e) =>
                              updateActiveEntry({
                                position: e.target.value as TheaterLorebookPosition,
                              })
                            }
                          >
                            <option value="before_char">角色设定前</option>
                            <option value="after_char">角色设定后</option>
                            <option value="at_depth">对话深度 @D</option>
                          </select>
                        </div>
                        <div>
                          <label className="text-[10.5px] text-[#7A664C]">深度 @D</label>
                          <input
                            type="number"
                            min="0"
                            max="32"
                            className={inputCls}
                            disabled={(activeEntry.position ?? "after_char") !== "at_depth"}
                            value={activeEntry.depth ?? 4}
                            onChange={(e) =>
                              updateActiveEntry({ depth: Math.max(0, Number(e.target.value) || 0) })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[10.5px] text-[#7A664C]">插入顺序 Order</label>
                          <input
                            type="number"
                            className={inputCls}
                            value={activeEntry.order ?? 100}
                            onChange={(e) =>
                              updateActiveEntry({ order: Number(e.target.value) || 100 })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[10.5px] text-[#7A664C]">预算优先级</label>
                          <input
                            type="number"
                            className={inputCls}
                            value={activeEntry.priority ?? 10}
                            onChange={(e) =>
                              updateActiveEntry({ priority: Number(e.target.value) || 10 })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[10.5px] text-[#7A664C]">扫描轮深</label>
                          <input
                            type="number"
                            min="0"
                            placeholder="默认"
                            className={inputCls}
                            value={activeEntry.scanDepth ?? ""}
                            onChange={(e) =>
                              updateActiveEntry({
                                scanDepth: e.target.value === "" ? null : Number(e.target.value),
                              })
                            }
                          />
                        </div>
                      </div>

                      <div className="flex min-h-0 flex-1 flex-col">
                        <div className="mb-1 flex items-center justify-between text-[10.5px] text-[#7A664C]">
                          <label>
                            词条正文（支持 {"{{char}}"} / {"{{user}}"} / {"{{getvar::k}}"}）
                          </label>
                          <span>{activeEntry.content.length} 字</span>
                        </div>
                        <textarea
                          className={`${inputCls} min-h-[180px] flex-1 resize-none leading-relaxed`}
                          value={activeEntry.content}
                          onChange={(e) => updateActiveEntry({ content: e.target.value })}
                          placeholder="输入该世界书词条注入给模型的设定内容……"
                        />
                      </div>
                    </div>
                  ) : (
                    <div className="flex h-full items-center justify-center text-[12.5px] text-[#8B7659]">
                      在左侧选择或新增一条词条进行编辑
                    </div>
                  )}
                </div>
              </div>

              <div className="flex items-center justify-end border-t border-[#E1D2B4] bg-[#F4E9D6]/90 px-3.5 py-2">
                <button
                  type="button"
                  onClick={() => void handleSaveWorldbook()}
                  disabled={busy}
                  className={btnPrimary}
                >
                  保存典籍修改
                </button>
              </div>
            </div>
          ) : (
            <div className={`${cardBg} flex items-center justify-center p-6 text-[13px] text-[#7D6A50]`}>
              请新建或导入一本世界书
            </div>
          )}
        </div>
      )}

      {/* ── SECTION 3: REGEX SCRIPTS ───────────────────────────────────── */}
      {section === "regex" && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-hidden p-3.5 md:grid-cols-[260px_minmax(0,1fr)]">
          <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
            {activeCard && (
              <div className="mb-2 flex rounded-[7px] border border-[#DFCEAE] bg-[#F5ECDB] p-0.5 text-[11.5px]">
                <button
                  type="button"
                  onClick={() => {
                    setRegexScope("global");
                    setEditingRegex(null);
                  }}
                  className={`flex-1 rounded-[5px] py-1 ${
                    regexScope === "global" ? "bg-[#FFFDF8] font-medium text-[#7F2A2A]" : "text-[#6D5A42]"
                  }`}
                >
                  全局正则 ({globalRegexScripts.length})
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setRegexScope("card");
                    setEditingRegex(null);
                  }}
                  className={`flex-1 rounded-[5px] py-1 ${
                    regexScope === "card" ? "bg-[#FFFDF8] font-medium text-[#7F2A2A]" : "text-[#6D5A42]"
                  }`}
                >
                  卡片正则 ({activeCard.regexScripts?.length ?? 0})
                </button>
              </div>
            )}

            <button
              type="button"
              onClick={() =>
                setEditingRegex({
                  id: "",
                  name: "新正则脚本",
                  enabled: true,
                  findRegex: "",
                  replaceString: "",
                  placement: ["ai_output"],
                  markdownOnly: false,
                  promptOnly: false,
                  runOnEdit: false,
                })
              }
              className={`${btnPrimary} mb-2 w-full`}
            >
              + 新增正则脚本
            </button>

            <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-0.5">
              {currentRegexList.map((rx) => (
                <button
                  key={rx.id}
                  type="button"
                  onClick={() => setEditingRegex(JSON.parse(JSON.stringify(rx)))}
                  className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors ${
                    editingRegex?.id === rx.id
                      ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                      : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                  } ${!rx.enabled ? "opacity-60" : ""}`}
                >
                  <div className="flex items-center justify-between gap-1">
                    <span className="truncate text-[12.5px] font-medium text-[#2C2116]">
                      {rx.name || rx.id}
                    </span>
                    <span className="text-[10px] text-[#8A7557]">
                      {rx.enabled ? "启用" : "停用"}
                    </span>
                  </div>
                  <div className="mt-0.5 truncate font-mono text-[10.5px] text-[#8B7658]">
                    {rx.findRegex}
                  </div>
                </button>
              ))}
              {currentRegexList.length === 0 && (
                <div className="rounded-[8px] border border-dashed border-[#D8C7A8] p-3 text-center text-[12px] text-[#8B7659]">
                  暂无正则脚本（导入含 extensions.regex_scripts 的酒馆卡会自动解析至此）。
                </div>
              )}
            </div>
          </div>

          <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden p-3.5`}>
            {editingRegex ? (
              <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <input
                    className={`${inputCls} max-w-[260px] font-medium`}
                    value={editingRegex.name}
                    placeholder="脚本名称（例如：隐藏思维链）"
                    onChange={(e) => setEditingRegex({ ...editingRegex, name: e.target.value })}
                  />
                  <label className="inline-flex cursor-pointer items-center gap-1.5 text-[12px] text-[#4C3B28]">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.enabled}
                      onChange={(e) =>
                        setEditingRegex({ ...editingRegex, enabled: e.target.checked })
                      }
                    />
                    启用该脚本
                  </label>
                </div>

                <div>
                  <label className="text-[11px] text-[#7A664C]">
                    匹配正则 Find Regex（支持 JS 风格 /pattern/gis 或普通正则）
                  </label>
                  <input
                    className={`${inputCls} font-mono`}
                    placeholder="/<thinking>[\s\S]*?<\/thinking>/gis"
                    value={editingRegex.findRegex}
                    onChange={(e) =>
                      setEditingRegex({ ...editingRegex, findRegex: e.target.value })
                    }
                  />
                </div>

                <div className="flex min-h-0 flex-1 flex-col">
                  <label className="mb-1 text-[11px] text-[#7A664C]">
                    替换文本 Replace String（支持 $1、$2、$& 捕获组，留空即删除匹配项）
                  </label>
                  <textarea
                    className={`${inputCls} min-h-[140px] flex-1 resize-none font-mono leading-relaxed`}
                    value={editingRegex.replaceString}
                    onChange={(e) =>
                      setEditingRegex({ ...editingRegex, replaceString: e.target.value })
                    }
                  />
                </div>

                <div className="flex flex-wrap items-center gap-4 text-[12px] text-[#4C3B28]">
                  <span className="text-[#7A664C]">作用时机：</span>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.placement.includes("user_input")}
                      onChange={() => toggleRegexPlacement("user_input")}
                    />
                    用户输入
                  </label>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.placement.includes("ai_output")}
                      onChange={() => toggleRegexPlacement("ai_output")}
                    />
                    角色回复
                  </label>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.placement.includes("prompt_only")}
                      onChange={() => toggleRegexPlacement("prompt_only")}
                    />
                    历史上下文发送前
                  </label>
                </div>

                <div className="flex flex-wrap items-center gap-4 text-[12px] text-[#4C3B28]">
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.markdownOnly}
                      onChange={(e) =>
                        setEditingRegex({ ...editingRegex, markdownOnly: e.target.checked })
                      }
                    />
                    仅影响展示（markdownOnly）
                  </label>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.promptOnly}
                      onChange={(e) =>
                        setEditingRegex({ ...editingRegex, promptOnly: e.target.checked })
                      }
                    />
                    仅影响提示词（promptOnly）
                  </label>
                </div>

                <div className="mt-auto flex items-center justify-between border-t border-[#E4D5B8] pt-3">
                  {editingRegex.id ? (
                    <button
                      type="button"
                      onClick={() => void handleDeleteRegex(editingRegex.id)}
                      disabled={busy}
                      className="rounded-[7px] border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1.5 text-[12px] text-[#9A3535]"
                    >
                      删除脚本
                    </button>
                  ) : (
                    <span />
                  )}
                  <button
                    type="button"
                    onClick={() => void handleSaveRegex()}
                    disabled={busy || !editingRegex.findRegex.trim()}
                    className={btnPrimary}
                  >
                    保存正则脚本
                  </button>
                </div>
              </div>
            ) : (
              <div className="flex h-full items-center justify-center text-[13px] text-[#7D6A50]">
                选择左侧正则脚本查看/编辑，或点击「+ 新增正则脚本」
              </div>
            )}
          </div>
        </div>
      )}

      {/* ── SECTION 4: CUSTOMIZABLE INK TYPOGRAPHY (`墨韵排版`) ────────── */}
      {section === "typography" && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-hidden p-3.5 lg:grid-cols-[minmax(0,1.2fr)_minmax(280px,0.8fr)]">
          {/* Left: Reference Palettes + Global Size + Per-Role Ink Controls */}
          <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
            <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-3.5">
              {/* Reference Palette Presets */}
              <div>
                <div className="mb-2 flex items-center justify-between">
                  <span className="text-[12.5px] font-medium text-[#3A2C1D]">
                    参考色盘方案（一键切换，随时可微调任意单项）
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      updateTypography(createDefaultTypographyConfig());
                      showFlash("已恢复默认「四墨典籍」排版");
                    }}
                    className={btnInk}
                  >
                    恢复默认
                  </button>
                </div>
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  {TYPOGRAPHY_PALETTE_PRESETS.map((p) => {
                    const active = typography.presetId === p.id;
                    return (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => updateTypography(applyPalettePreset(typography, p.id))}
                        className={`rounded-[8px] border p-2 text-left transition-colors ${
                          active
                            ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                            : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                        }`}
                      >
                        <div className="flex items-center justify-between gap-1">
                          <span className="text-[12.5px] font-medium text-[#2C2116]">{p.name}</span>
                          <span className="flex items-center gap-1">
                            {p.previewDots.map((hex, i) => (
                              <span
                                key={i}
                                className="h-2.5 w-2.5 rounded-full border border-black/15"
                                style={{ backgroundColor: hex }}
                              />
                            ))}
                          </span>
                        </div>
                        <div className="mt-1 line-clamp-2 text-[10.5px] leading-snug text-[#7D694F]">
                          {p.hint}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Global Reading Size, Line Height & Worldbook Gloss */}
              <div className="rounded-[8px] border border-[#E5D7BC] bg-[#F7EFE0]/70 p-3">
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div>
                    <div className="mb-1 flex items-center justify-between text-[11.5px] text-[#5A4731]">
                      <span>正文字号</span>
                      <span className="font-mono">{typography.baseFontSize.toFixed(1)} px</span>
                    </div>
                    <input
                      type="range"
                      min="13"
                      max="21"
                      step="0.5"
                      className="w-full cursor-pointer accent-[#8E3535]"
                      value={typography.baseFontSize}
                      onChange={(e) =>
                        updateTypography({
                          ...typography,
                          baseFontSize: Number(e.target.value),
                        })
                      }
                    />
                  </div>
                  <div>
                    <div className="mb-1 flex items-center justify-between text-[11.5px] text-[#5A4731]">
                      <span>行距疏密</span>
                      <span className="font-mono">{typography.lineHeight.toFixed(2)}</span>
                    </div>
                    <input
                      type="range"
                      min="1.55"
                      max="2.2"
                      step="0.05"
                      className="w-full cursor-pointer accent-[#8E3535]"
                      value={typography.lineHeight}
                      onChange={(e) =>
                        updateTypography({
                          ...typography,
                          lineHeight: Number(e.target.value),
                        })
                      }
                    />
                  </div>
                </div>

                <div className="mt-2.5 space-y-2 border-t border-[#E4D5B8] pt-2.5 text-[12px]">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.inferActionDialogue}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            inferActionDialogue: e.target.checked,
                          })
                        }
                      />
                      自动识别括号动作外的裸台词为角色对白（兼容不写引号的剧本式回复）
                    </label>
                  </div>

                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.worldbookGlossEnabled}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            worldbookGlossEnabled: e.target.checked,
                          })
                        }
                      />
                      正文自动标注激活世界书关键词（细点下划线 + 悬停查看设定注脚）
                    </label>
                    {typography.worldbookGlossEnabled && (
                      <label className="inline-flex items-center gap-1.5 text-[11px] text-[#6E5A42]">
                        <span>注脚墨色</span>
                        <input
                          type="color"
                          value={typography.worldbookGlossColor}
                          onChange={(e) =>
                            updateTypography({
                              ...typography,
                              worldbookGlossColor: e.target.value,
                            })
                          }
                          className="h-5 w-6 cursor-pointer rounded border border-[#D4C2A2] bg-transparent p-0"
                        />
                      </label>
                    )}
                  </div>

                  <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-[#E8DAC0] pt-2">
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.showLeftStatusPanel}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            showLeftStatusPanel: e.target.checked,
                          })
                        }
                      />
                      左手页扉页收纳状态栏与人物档案
                    </label>
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.showModelLogo}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            showModelLogo: e.target.checked,
                          })
                        }
                      />
                      显示模型厂商 Logo
                    </label>
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.showMetricsFooter}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            showMetricsFooter: e.target.checked,
                          })
                        }
                      />
                      显示消耗 / TPS / 缓存 / 费用铭文
                    </label>
                    <label className="inline-flex items-center gap-1 text-[11.5px] text-[#6E5A42]">
                      <span>计价币种</span>
                      <select
                        className="rounded border border-[#D4C2A2] bg-[#FFFDF8] px-1.5 py-0.5 text-[11px] text-[#3A2C1D]"
                        value={typography.currencyUnit}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            currencyUnit: e.target.value === "USD" ? "USD" : "CNY",
                          })
                        }
                      >
                        <option value="CNY">¥ 人民币 (按 {typography.cnyRate})</option>
                        <option value="USD">$ 美元</option>
                      </select>
                    </label>
                  </div>
                </div>
              </div>

              {/* Per-Semantic-Role Customizer */}
              <div className="space-y-2">
                <div className="text-[12.5px] font-medium text-[#3A2C1D]">
                  分项文本样式（颜色 / 粗体 / 斜体 / 下划线 / 微底纹 / 字号比例）
                </div>
                {SEMANTIC_ROLE_META.map(({ key, label, tokenHint }) => {
                  const st = typography.roles[key];
                  return (
                    <div
                      key={key}
                      className="rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8] p-2.5"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-baseline gap-2">
                          <span
                            className="text-[13px]"
                            style={{
                              color: st.color,
                              fontWeight: st.bold ? 600 : 400,
                              fontStyle: st.italic ? "italic" : "normal",
                              textDecoration: st.underline ? "underline dotted" : "none",
                            }}
                          >
                            {label}
                          </span>
                          <span className="text-[11px] text-[#8E7858]">{tokenHint}</span>
                        </div>

                        <div className="flex flex-wrap items-center gap-1.5 text-[11.5px]">
                          <button
                            type="button"
                            onClick={() => updateRoleStyle(key, { bold: !st.bold })}
                            className={`rounded border px-2 py-0.5 font-semibold transition-colors ${
                              st.bold
                                ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                                : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                            }`}
                            title="切换粗体"
                          >
                            B 粗体
                          </button>
                          <button
                            type="button"
                            onClick={() => updateRoleStyle(key, { italic: !st.italic })}
                            className={`rounded border px-2 py-0.5 italic transition-colors ${
                              st.italic
                                ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                                : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                            }`}
                            title="切换斜体"
                          >
                            I 斜体
                          </button>
                          <button
                            type="button"
                            onClick={() => updateRoleStyle(key, { underline: !st.underline })}
                            className={`rounded border px-2 py-0.5 underline transition-colors ${
                              st.underline
                                ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                                : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                            }`}
                            title="切换下划线"
                          >
                            U 划线
                          </button>
                          <button
                            type="button"
                            onClick={() => updateRoleStyle(key, { subtleBg: !st.subtleBg })}
                            className={`rounded border px-2 py-0.5 transition-colors ${
                              st.subtleBg
                                ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                                : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                            }`}
                            title="切换淡纸底纹"
                          >
                            微底纹
                          </button>
                          <select
                            className="rounded border border-[#DDD0B6] bg-[#FAF4E8] px-1.5 py-0.5 text-[11px] text-[#4C3B28]"
                            value={String(st.fontScale)}
                            onChange={(e) =>
                              updateRoleStyle(key, { fontScale: Number(e.target.value) })
                            }
                            title="相对正文字号缩放"
                          >
                            <option value="0.9">90%</option>
                            <option value="0.95">95%</option>
                            <option value="0.97">97%</option>
                            <option value="1">100%</option>
                            <option value="1.02">102%</option>
                            <option value="1.05">105%</option>
                            <option value="1.1">110%</option>
                          </select>
                        </div>
                      </div>

                      {/* Ink swatches + free color picker */}
                      <div className="mt-2 flex flex-wrap items-center gap-1.5">
                        {PARCHMENT_INK_SWATCHES.map((sw) => {
                          const selected = st.color.toLowerCase() === sw.hex.toLowerCase();
                          return (
                            <button
                              key={sw.hex}
                              type="button"
                              onClick={() => updateRoleStyle(key, { color: sw.hex })}
                              title={`${sw.name} (${sw.hex})`}
                              className={`h-5 w-5 rounded-full border transition-transform ${
                                selected
                                  ? "scale-110 border-[#2B1F16] ring-2 ring-[#C5A265]"
                                  : "border-black/20 hover:scale-105"
                              }`}
                              style={{ backgroundColor: sw.hex }}
                            />
                          );
                        })}
                        <label
                          className="ml-1 inline-flex cursor-pointer items-center gap-1 rounded border border-[#DDD0B6] bg-[#FAF4E8] px-1.5 py-0.5 text-[10.5px] text-[#6B5842]"
                          title="自由取色"
                        >
                          <input
                            type="color"
                            value={st.color}
                            onChange={(e) => updateRoleStyle(key, { color: e.target.value })}
                            className="h-3.5 w-4 cursor-pointer border-0 bg-transparent p-0"
                          />
                          <span className="font-mono">{st.color.toUpperCase()}</span>
                        </label>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </div>

          {/* Right: Real-time Sunlit Parchment Sample Page Preview */}
          <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden p-4`}>
            <div className="mb-2.5 flex items-baseline justify-between border-b border-[#E3D3B3] pb-2">
              <span className="text-[13px] font-semibold text-[#2E2317]">羊皮纸实景样张预览</span>
              <span className="text-[10.5px] text-[#8A7557]">
                实时同步至《妮可冒险谭》· 悬停虚线词可看世界书注脚
              </span>
            </div>
            <div
              className="min-h-0 flex-1 overflow-y-auto rounded-[10px] border border-[#E2D2B2] bg-[#FAF5EA] p-4 whitespace-pre-wrap shadow-inner"
              style={{
                fontSize: `${typography.baseFontSize}px`,
                lineHeight: typography.lineHeight,
              }}
            >
              {samplePreviewRuns.map((run, idx) =>
                renderTheaterStyledRun(run, run.text, `tp-${idx}`, typography),
              )}
            </div>
            <div className="mt-2.5 text-[11px] leading-relaxed text-[#7D6950]">
              注：角色卡若自带显式 <code className="font-mono">&lt;font color&gt;</code> 或{" "}
              <code className="font-mono">&lt;span style=&quot;color&quot;&gt;</code>{" "}
              标签，将自动优先保留卡片原色并适配羊皮纸对比度。
            </div>
          </div>
        </div>
      )}

      {/* ── SECTION 5: PROMPT & LOREBOOK HIT INSPECTOR ─────────────────── */}
      {section === "inspector" && activeSession && (
        <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden p-3.5">
          <div className="flex items-center gap-2">
            <input
              className={inputCls}
              placeholder="输入模拟的下一句玩家台词，预览最终发给模型的完整消息栈与命中的世界书……"
              value={previewInput}
              onChange={(e) => setPreviewInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleRunPromptPreview();
              }}
            />
            <button
              type="button"
              onClick={() => void handleRunPromptPreview()}
              disabled={busy}
              className={`${btnPrimary} shrink-0`}
            >
              实时拼装预览
            </button>
          </div>

          {previewTrace ? (
            <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-hidden lg:grid-cols-[300px_minmax(0,1fr)]">
              {/* Left: summary + lorebook hits */}
              <div className={`${cardBg} flex min-h-0 flex-col gap-3 overflow-y-auto p-3`}>
                <div className="space-y-1 text-[12px]">
                  <div className="font-medium text-[#2E2317]">
                    预设：{previewTrace.presetName}
                  </div>
                  <div className="text-[#6F5C43]">
                    模式：{previewTrace.outputMode === "direct_narrative" ? "叙事直出" : "导演 NDJSON"} ·
                    总字符 {previewTrace.totalChars} · 历史 {previewTrace.historyTurnsIncluded} 轮
                  </div>
                  {previewTrace.appliedRegexNames.length > 0 && (
                    <div className="text-[11px] text-[#5B4631]">
                      生效正则：{previewTrace.appliedRegexNames.join("、")}
                    </div>
                  )}
                  {previewTrace.warnings.map((w, i) => (
                    <div
                      key={i}
                      className="rounded border border-[#DFB5AE] bg-[#FAF0EE] px-2 py-1 text-[11px] text-[#9A3535]"
                    >
                      {w}
                    </div>
                  ))}
                </div>

                <div>
                  <div className="mb-1.5 text-[12px] font-medium text-[#3A2C1D]">
                    命中世界书词条（{previewTrace.lorebookHits.length}）
                  </div>
                  <div className="space-y-1.5">
                    {previewTrace.lorebookHits.map((hit, i) => (
                      <div
                        key={`${hit.entryId}_${i}`}
                        className="rounded-[7px] border border-[#E6D7BC] bg-[#FFFDF8] p-2 text-[11.5px]"
                      >
                        <div className="flex items-center justify-between gap-1 font-medium text-[#2F2418]">
                          <span className="truncate">{hit.entryName}</span>
                          <span className="shrink-0 rounded bg-[#F5E1DC] px-1.5 py-0.5 text-[10px] text-[#8A3030]">
                            {hit.reason}
                          </span>
                        </div>
                        <div className="mt-0.5 text-[10.5px] text-[#836F54]">
                          {hit.worldbookName} · {POS_LABEL[hit.position]}
                          {hit.position === "at_depth" ? `(${hit.depth})` : ""} · {hit.chars} 字
                        </div>
                      </div>
                    ))}
                    {previewTrace.lorebookHits.length === 0 && (
                      <div className="text-[11.5px] text-[#8D785B]">本轮未命中任何世界书词条。</div>
                    )}
                  </div>
                </div>
              </div>

              {/* Right: assembled messages[] stack */}
              <div className={`${cardBg} min-h-0 space-y-2 overflow-y-auto p-3`}>
                <div className="text-[12px] font-medium text-[#3A2C1D]">
                  最终发送消息数组（共 {previewTrace.messages.length} 条）
                </div>
                {previewTrace.messages.map((msg, idx) => {
                  const open = expandedTraceMsgIdx === idx;
                  return (
                    <div
                      key={idx}
                      className="rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8]"
                    >
                      <button
                        type="button"
                        onClick={() => setExpandedTraceMsgIdx(open ? null : idx)}
                        className="flex w-full items-center justify-between gap-2 px-2.5 py-1.5 text-left text-[12px]"
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <span className="rounded bg-[#EAE0CE] px-1.5 py-0.5 font-mono text-[10px] uppercase text-[#4B3926]">
                            {msg.role}
                          </span>
                          <span className="truncate font-medium text-[#2F2418]">{msg.source}</span>
                        </div>
                        <span className="shrink-0 text-[10.5px] text-[#8A7557]">
                          {msg.content.length} 字 {open ? "▲" : "▼"}
                        </span>
                      </button>
                      {open && (
                        <pre className="max-h-72 overflow-auto whitespace-pre-wrap border-t border-[#ECE0C8] bg-[#FAF5EA] p-2.5 font-mono text-[11px] leading-relaxed text-[#3A2D1F]">
                          {msg.content}
                        </pre>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          ) : (
            <div className={`${cardBg} flex flex-1 items-center justify-center text-[13px] text-[#7D6A50]`}>
              点击「实时拼装预览」或发送一轮对话后，可在此检视实际发送的 Prompt 栈与世界书命中记录。
            </div>
          )}
        </div>
      )}
    </div>
  );
}
