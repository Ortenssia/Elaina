import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type Dispatch,
  type MutableRefObject,
  type SetStateAction,
} from "react";
import {
  isSPresetOutputActive,
  isSPresetRequestActive,
  resolveEffectivePresetCapabilities,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterInjectionPosition,
  type TheaterOutputProtocolMode,
  type TheaterPrefillMode,
  type TheaterPreset,
  type TheaterPresetPromptCapabilities,
  type TheaterPromptBlock,
  type TheaterPromptRole,
  type TheaterRegexScript,
  type TheaterRoleMergeStrategy,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterSPresetConfig,
} from "../../../Service/theaterApi";
import {
  formatCleanDecimal,
  GrimoireButton,
  GrimoireCheckbox,
} from "../../Grimoire/GrimoireControls";
import { Select } from "../../ui/select";
import { confirmTheaterAction } from "../theaterConfirmStore";
import {
  assetBadgeToneClass,
  classifyTheaterPreset,
  PRESET_SCOPE_QUICK_OPTIONS,
} from "../theaterAssetBadges";
import {
  createEmptySPresetConfig,
  formatByteSize,
  makeClientId,
  parseOptionalInt,
  ROLE_LABEL,
} from "./codexHelpers";
import type { CodexHydrationBridge, CodexSharedTabProps } from "./codexTypes";

export interface PresetsTabProps extends CodexSharedTabProps {
  presets: TheaterPreset[];
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  cardPresetPrefs: Record<string, string>;
  activePresetId: string;
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  onSessionUpdated?: (session: TheaterSession) => void;
  selectedPresetId: string;
  onSelectedPresetIdChange: (nextId: string) => void;
  initialPresetSubTab?: "basic" | "tuning" | "spreset" | "regex";
  proseMonoMode: boolean;
  setProseMonoMode: Dispatch<SetStateAction<boolean>>;
  presetBlockScrollMapRef: MutableRefObject<Map<string, number>>;
  hydration: CodexHydrationBridge;
}

export default function PresetsTab({
  ui,
  isDarkCodex,
  busy,
  setBusy,
  setNotice,
  showFlash,
  reloadAll,
  onReportDirty,
  presets,
  cards,
  sessions,
  cardPresetPrefs,
  activePresetId,
  activeSession,
  activeCard,
  onSessionUpdated,
  selectedPresetId,
  onSelectedPresetIdChange,
  initialPresetSubTab,
  proseMonoMode,
  setProseMonoMode,
  presetBlockScrollMapRef,
  hydration,
}: PresetsTabProps) {
  const { cardBg, inputCls, selectTone, proseTextareaCls, checkCls } = ui;

  const [presetDraft, setPresetDraft] = useState<TheaterPreset | null>(null);
  const [presetSubTab, setPresetSubTab] = useState<"basic" | "tuning" | "spreset" | "regex">(
    initialPresetSubTab ?? "basic",
  );
  const [presetRegexSearch, setPresetRegexSearch] = useState("");
  const [expandedPresetRegexId, setExpandedPresetRegexId] = useState<string | null>(null);
  const lastLoadedPresetRef = useRef<{ id: string; json: string } | null>(null);
  const presetDirtyRef = useRef(false);
  const [expandedBlockId, setExpandedBlockId] = useState<string | null>(null);
  const [promptSearch, setPromptSearch] = useState("");
  const [promptEnabledOnly, setPromptEnabledOnly] = useState(false);
  const [collapsedPromptGroups, setCollapsedPromptGroups] = useState<Record<string, boolean>>({});
  const [presetStorageEntries, setPresetStorageEntries] = useState<Record<string, string>>({});
  const [presetStorageRawJson, setPresetStorageRawJson] = useState<string>("{}");
  const [presetStorageRawError, setPresetStorageRawError] = useState<string | null>(null);
  const [presetStorageLoading, setPresetStorageLoading] = useState(false);
  const [presetStorageDirty, setPresetStorageDirty] = useState(false);
  const [expandedSpresetScript, setExpandedSpresetScript] = useState<
    "finalRequest" | "outputScript" | "toolFormatter" | null
  >(null);
  const [presetFilterQuery, setPresetFilterQuery] = useState<string>("");
  const [presetCategoryFilter, setPresetCategoryFilter] = useState<
    "all" | "general" | "card_bound" | "dedicated" | "spreset" | "scripted"
  >("all");

  const presetImportRef = useRef<HTMLInputElement | null>(null);
  const presetBlockTextareaRef = useRef<HTMLTextAreaElement | null>(null);
  const presetEditorScrollRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (presetEditorScrollRef.current) {
      presetEditorScrollRef.current.scrollTop = 0;
    }
  }, [selectedPresetId, presetSubTab]);

  useEffect(() => {
    if (initialPresetSubTab) {
      setPresetSubTab(initialPresetSubTab);
    }
  }, [initialPresetSubTab]);

  useEffect(() => {
    const pid = presetDraft?.id;
    if (!pid || presetSubTab !== "spreset") return;
    let cancelled = false;
    setPresetStorageLoading(true);
    setPresetStorageRawError(null);
    theaterApi
      .getPresetStorage(pid)
      .then((res) => {
        if (cancelled) return;
        const entries = res.entries ?? {};
        setPresetStorageEntries(entries);
        setPresetStorageRawJson(JSON.stringify(entries, null, 2));
        setPresetStorageDirty(false);
      })
      .catch((err) => {
        if (cancelled) return;
        setNotice(`载入预设隔离存储失败：${String(err)}`);
      })
      .finally(() => {
        if (!cancelled) setPresetStorageLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [presetDraft?.id, presetSubTab]);

  const savedSelectedPreset = useMemo(
    () => (presetDraft?.id ? (presets.find((p) => p.id === presetDraft.id) ?? null) : null),
    [presets, presetDraft?.id],
  );
  const presetDirty = useMemo(() => {
    if (!presetDraft || !savedSelectedPreset) return false;
    if (presetDraft.slim || savedSelectedPreset.slim) return false;
    return JSON.stringify(presetDraft) !== JSON.stringify(savedSelectedPreset);
  }, [presetDraft, savedSelectedPreset]);
  presetDirtyRef.current = presetDirty;

  useEffect(() => {
    onReportDirty?.({
      dirty: presetDirty || presetStorageDirty,
      label: "叙事预设",
    });
  }, [presetDirty, presetStorageDirty, onReportDirty]);

  useEffect(() => {
    return () => {
      onReportDirty?.({ dirty: false, label: "叙事预设" });
    };
  }, [onReportDirty]);

  // Sync selected preset draft without silently wiping unsaved edits on snapshot refresh
  useEffect(() => {
    if (presets.length === 0) return;
    const targetId =
      selectedPresetId && presets.some((p) => p.id === selectedPresetId)
        ? selectedPresetId
        : activeSession?.presetId && presets.some((p) => p.id === activeSession.presetId)
          ? activeSession.presetId
          : activePresetId || presets[0].id;
    const switchingPreset = targetId !== selectedPresetId;
    if (switchingPreset) {
      onSelectedPresetIdChange(targetId);
    }
    const found = presets.find((p) => p.id === targetId);
    if (!found) return;
    if (found.slim) {
      hydration.hydrateSlimPreset(found.id);
    }
    const foundJson = JSON.stringify(found);
    const sameLoadedPreset =
      !switchingPreset &&
      presetDraft?.id === targetId &&
      lastLoadedPresetRef.current?.id === targetId;
    if (sameLoadedPreset) {
      if (presetDirtyRef.current && !presetDraft?.slim) {
        // Preserve unsaved user edits in `presetDraft` across background `reloadAll()` refreshes.
        return;
      }
      if (lastLoadedPresetRef.current?.json === foundJson) {
        return;
      }
    }
    lastLoadedPresetRef.current = { id: found.id, json: foundJson };
    setPresetDraft(JSON.parse(foundJson));
  }, [presets, selectedPresetId, activeSession?.presetId, activePresetId]);

  const activePresetBlockScrollKey =
    selectedPresetId && expandedBlockId ? `${selectedPresetId}:${expandedBlockId}` : "";

  useLayoutEffect(() => {
    const el = presetBlockTextareaRef.current;
    if (!el || !activePresetBlockScrollKey) return;
    el.scrollTop = presetBlockScrollMapRef.current.get(activePresetBlockScrollKey) ?? 0;
  }, [activePresetBlockScrollKey, presetBlockScrollMapRef]);

  const handleSelectPreset = (nextId: string) => {
    if (nextId === selectedPresetId) return;
    const applySwitch = () => {
      setExpandedPresetRegexId(null);
      setPresetStorageDirty(false);
      onSelectedPresetIdChange(nextId);
    };
    if (presetDirtyRef.current || presetStorageDirty) {
      void confirmTheaterAction({
        title: "放弃预设修改？",
        message: "当前叙事预设存在未保存的修改，切换预设将放弃这些修改。确定切换？",
        confirmLabel: "确定切换",
        cancelLabel: "继续编辑",
      }).then((ok) => {
        if (ok) applySwitch();
      });
      return;
    }
    applySwitch();
  };

  const isSelectedPresetHydrating = Boolean(
    presetDraft?.slim || (selectedPresetId && hydration.hydratingPresetId === selectedPresetId),
  );

  const handleSavePreset = async () => {
    if (!presetDraft || presetDraft.slim || hydration.hydratingPresetId === presetDraft.id) {
      showFlash("预设详情正在加载中，请稍候再保存");
      return;
    }
    setBusy(true);
    try {
      const saved = await theaterApi.savePreset(presetDraft);
      const normalizedSaved: TheaterPreset = {
        ...saved,
        slim: false,
        promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
        regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
        helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
      };
      hydration.mergeHydratedPresetIntoSnapshot(normalizedSaved);
      const savedJson = JSON.stringify(normalizedSaved);
      lastLoadedPresetRef.current = { id: normalizedSaved.id, json: savedJson };
      onSelectedPresetIdChange(normalizedSaved.id);
      setPresetDraft(JSON.parse(savedJson));
      await reloadAll();
      showFlash(`已保存卷轴预设「${normalizedSaved.name}」`);
    } catch (err) {
      showFlash(`保存预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleCreatePreset = async () => {
    setBusy(true);
    try {
      let base = presetDraft ?? presets[0] ?? null;
      if (base?.slim && base.id) {
        base = await theaterApi.getPreset(base.id);
      }
      const cloned: TheaterPreset = base
        ? {
            ...JSON.parse(JSON.stringify(base)),
            id: "",
            name: `${base.name} · 副本`,
            builtin: false,
            slim: false,
            capabilities:
              base.capabilities != null
                ? { ...base.capabilities }
                : base.builtin
                  ? resolveEffectivePresetCapabilities(base)
                  : null,
            description: "自定义剧场叙事卷轴预设",
          }
        : {
            id: "",
            name: "新建叙事预设",
            description: "自定义剧场叙事卷轴预设",
            builtin: false,
            outputMode: "direct_narrative",
            roleMerge: "native",
            prefillMode: "disabled",
            assistantPrefill: "",
            sampling: {
              temperature: 0.9,
              topP: 0.95,
              maxTokens: 1800,
              contextBudgetChars: 24000,
              contextBudgetTokens: null,
              stop: [],
            },
            lorebookMaxEntries: 32,
            lorebookMaxChars: 24000,
            lorebookSemanticThreshold: 0.8,
            lorebookRecursiveDepth: 2,
            prompts: [],
            regexScripts: [],
            updatedAt: "",
          };
      const saved = await theaterApi.savePreset(cloned);
      hydration.mergeHydratedPresetIntoSnapshot({
        ...saved,
        slim: false,
        promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
        regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
        helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
      });
      onSelectedPresetIdChange(saved.id);
      await reloadAll();
      showFlash(`已新建预设「${saved.name}」`);
    } catch (err) {
      showFlash(`新建预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDeletePreset = async (id: string) => {
    setBusy(true);
    try {
      await theaterApi.deletePreset(id);
      onSelectedPresetIdChange("");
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
      onSelectedPresetIdChange(imported.id);
      await reloadAll();
      const hasSpreset = isSPresetRequestActive(imported) || isSPresetOutputActive(imported);
      showFlash(
        `已导入酒馆预设「${imported.name}」（共 ${imported.prompts.length} 个槽位${
          hasSpreset ? " · 已识别 SPreset 隔离管线" : ""
        }）`,
      );
    } catch (err) {
      showFlash(`导入预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleExportPresetJson = async (presetId: string, fallbackName: string) => {
    if (!presetId) return;
    setBusy(true);
    try {
      const res = await theaterApi.exportPresetJson(presetId);
      const rawJson = typeof res?.json === "string" ? res.json : "";
      if (!rawJson) {
        showFlash("导出预设失败：后端未返回有效 JSON 内容");
        return;
      }
      const filename =
        typeof res?.filename === "string" && res.filename.trim()
          ? res.filename.trim()
          : `${fallbackName || "preset"}.json`;
      const blob = new Blob([rawJson], { type: "application/json;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      showFlash(`已导出预设 JSON：「${fallbackName || filename}」`);
    } catch (err) {
      showFlash(`导出预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSavePresetStorage = async () => {
    if (!presetDraft?.id) return;
    try {
      const parsed = JSON.parse(presetStorageRawJson || "{}");
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        setPresetStorageRawError("存储内容必须是 JSON 键值对对象（Record<string, string>）");
        return;
      }
      const normalized: Record<string, string> = {};
      for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
        if (v === null || v === undefined) continue;
        normalized[k] = typeof v === "string" ? v : JSON.stringify(v);
      }
      setBusy(true);
      const res = await theaterApi.setPresetStorage(presetDraft.id, normalized);
      setPresetStorageEntries(res.entries ?? normalized);
      setPresetStorageRawJson(JSON.stringify(res.entries ?? normalized, null, 2));
      setPresetStorageRawError(null);
      setPresetStorageDirty(false);
      showFlash("已保存预设隔离存储（presetStorage）");
    } catch (err) {
      setPresetStorageRawError(`JSON 解析或保存失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleClearPresetStorage = async () => {
    if (!presetDraft?.id) return;
    setBusy(true);
    try {
      await theaterApi.setPresetStorage(presetDraft.id, {});
      setPresetStorageEntries({});
      setPresetStorageRawJson("{}");
      setPresetStorageRawError(null);
      setPresetStorageDirty(false);
      showFlash("已清空当前预设的隔离存储");
    } catch (err) {
      showFlash(`清空存储失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const updateCatGodOracleState = (
    mutator: (prev: Record<string, unknown>) => Record<string, unknown>,
  ) => {
    let currentObj: Record<string, unknown> = {
      mode: "theater",
      deepThink: false,
      chat: { autoReturn: true },
    };
    const raw = presetStorageEntries.CatGod_Oracle_State;
    if (typeof raw === "string" && raw.trim()) {
      try {
        const parsed = JSON.parse(raw);
        if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
          currentObj = parsed as Record<string, unknown>;
        }
      } catch {
        // Fallback to clean default object
      }
    }
    const nextObj = mutator(currentObj);
    const nextEntries = {
      ...presetStorageEntries,
      CatGod_Oracle_State: JSON.stringify(nextObj),
    };
    setPresetStorageEntries(nextEntries);
    setPresetStorageRawJson(JSON.stringify(nextEntries, null, 2));
    setPresetStorageRawError(null);
    setPresetStorageDirty(true);
  };

  const handleSetGlobalPreset = async (id: string) => {
    setBusy(true);
    try {
      let savedDraft = false;
      if (presetDirtyRef.current && presetDraft && !presetDraft.slim && presetDraft.id === id) {
        const saved = await theaterApi.savePreset(presetDraft);
        const normalizedSaved: TheaterPreset = {
          ...saved,
          slim: false,
          promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
          regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
          helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
        };
        hydration.mergeHydratedPresetIntoSnapshot(normalizedSaved);
        const savedJson = JSON.stringify(normalizedSaved);
        lastLoadedPresetRef.current = { id: normalizedSaved.id, json: savedJson };
        setPresetDraft(JSON.parse(savedJson));
        savedDraft = true;
      }
      await theaterApi.setActivePreset(id);
      await reloadAll();
      const pinnedId = activeSession?.presetId;
      if (pinnedId && pinnedId !== id) {
        const pinnedName = presets.find((p) => p.id === pinnedId)?.name ?? pinnedId;
        showFlash(
          `已${savedDraft ? "保存修改并" : ""}设为全局默认（当前篇章仍锁定在「${pinnedName}」，点「跟随全局默认」可切换）`,
        );
      } else {
        showFlash(savedDraft ? "已保存修改并设为全局默认剧场预设" : "已设为全局默认剧场预设");
      }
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
      let savedDraft = false;
      if (presetDirtyRef.current && presetDraft && !presetDraft.slim && presetDraft.id === id) {
        const saved = await theaterApi.savePreset(presetDraft);
        const normalizedSaved: TheaterPreset = {
          ...saved,
          slim: false,
          promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
          regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
          helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
        };
        hydration.mergeHydratedPresetIntoSnapshot(normalizedSaved);
        const savedJson = JSON.stringify(normalizedSaved);
        lastLoadedPresetRef.current = { id: normalizedSaved.id, json: savedJson };
        setPresetDraft(JSON.parse(savedJson));
        savedDraft = true;
      }
      const updated = await theaterApi.updateSettings(activeSession.id, { presetId: id });
      onSessionUpdated?.(updated);
      await reloadAll();
      showFlash(savedDraft ? "已保存修改并应用于当前篇章" : "已为当前篇章切换叙事预设");
    } catch (err) {
      showFlash(`切换预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleUnpinSessionPreset = async () => {
    if (!activeSession) return;
    setBusy(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, { presetId: null });
      onSessionUpdated?.(updated);
      await reloadAll();
      showFlash("当前篇章已改为跟随全局默认预设");
    } catch (err) {
      showFlash(`取消单场预设锁定失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSetCardBoundPreset = async (
    cardId: string,
    presetId: string | null,
    cardName?: string,
  ) => {
    setBusy(true);
    try {
      await theaterApi.setCardPresetPref(cardId, presetId);
      await reloadAll();
      const label = cardName || cardId;
      showFlash(
        presetId
          ? `已将预设绑定为「${label}」的专属预设（新开篇章自动使用）`
          : `已取消「${label}」的专属预设绑定`,
      );
    } catch (err) {
      showFlash(`更新角色预设绑定失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const updatePresetRegexScriptAt = (index: number, patch: Partial<TheaterRegexScript>) => {
    setPresetDraft((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        regexScripts: prev.regexScripts.map((rx, i) => (i === index ? { ...rx, ...patch } : rx)),
      };
    });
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

  return (
    <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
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

      {/* Left preset index */}
      <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
        <div className="mb-2 flex items-center gap-2">
          <GrimoireButton
            variant="parchment"
            size="sm"
            onClick={handleCreatePreset}
            disabled={busy}
            className="flex-1"
          >
            + 新建
          </GrimoireButton>
          <GrimoireButton
            variant="seal"
            size="sm"
            onClick={() => presetImportRef.current?.click()}
            disabled={busy}
            className="flex-1"
          >
            导入 JSON
          </GrimoireButton>
        </div>

        <div className="mb-2 relative">
          <input
            type="search"
            value={presetFilterQuery}
            onChange={(e) => setPresetFilterQuery(e.target.value)}
            placeholder="筛选预设卷名或专用标记…"
            aria-label="筛选叙事预设"
            className={`${inputCls} !py-1.5 text-[12.5px]`}
          />
        </div>

        <div className="mb-2 flex flex-wrap gap-1.5">
          {(
            [
              ["all", "全部"],
              ["card_bound", "🔗 绑卡"],
              ["general", "通用"],
              ["dedicated", "专用"],
              ["spreset", "SPreset"],
              ["scripted", "含脚本"],
            ] as const
          ).map(([key, label]) => (
            <button
              key={key}
              type="button"
              onClick={() => setPresetCategoryFilter(key)}
              className={`rounded-full border px-2 py-0.5 text-[11.5px] transition-colors cursor-pointer ${
                presetCategoryFilter === key
                  ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#862D3A]"
                  : "border-[#DFCFAF] bg-[#FBF6EA]/70 text-[#7A6347] hover:border-[#C5A265]"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="min-h-0 flex-1 divide-y divide-[#E4D5B8]/70 overflow-y-auto pr-0.5">
          {(() => {
            const q = presetFilterQuery.trim().toLowerCase();
            const presetBindingCtx = { cards, cardPresetPrefs, sessions, activePresetId };
            const visiblePresets = presets.filter((p) => {
              const cls = classifyTheaterPreset(p, presetBindingCtx);
              if (presetCategoryFilter === "card_bound" && !cls.isCardBound) return false;
              if (presetCategoryFilter === "general" && cls.isDedicated) return false;
              if (presetCategoryFilter === "dedicated" && !cls.isDedicated) return false;
              if (presetCategoryFilter === "spreset" && !cls.hasSpreset) return false;
              if (presetCategoryFilter === "scripted" && cls.helperScriptCount === 0) {
                return false;
              }
              if (!q) return true;
              const hay = [
                p.name,
                cls.effectiveScopeTag,
                ...cls.cardBinding.boundCards.map((c) => c.name),
                ...cls.badges.map((b) => b.label),
              ]
                .join(" ")
                .toLowerCase();
              return hay.includes(q);
            });
            if (visiblePresets.length === 0) {
              return (
                <div className="px-2 py-4 text-center text-[12.5px] text-[#8B7659]">
                  当前筛选条件下无匹配预设
                </div>
              );
            }
            return visiblePresets.map((p) => {
              const selected = p.id === selectedPresetId;
              const isGlobal = p.id === activePresetId;
              const isSession = activeSession?.presetId === p.id;
              const cls = classifyTheaterPreset(p, presetBindingCtx);
              const metaParts: string[] = [];
              if (p.builtin) metaParts.push("内置");
              if (activeSession && !activeSession.presetId && isGlobal) {
                metaParts.push("本场跟随");
              }
              metaParts.push(p.outputMode === "direct_narrative" ? "叙事直出" : "NDJSON");
              if (cls.cardBinding.pinnedSessionCount > 0) {
                metaParts.push(`${cls.cardBinding.pinnedSessionCount}场锁定`);
              }
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => handleSelectPreset(p.id)}
                  className={`w-full px-2.5 py-2.5 text-left transition-colors cursor-pointer ${
                    selected
                      ? "bg-[#F2E3D4]/75 shadow-[inset_2px_0_0_#8E3535]"
                      : "hover:bg-[#F5EBD7]/65"
                  }`}
                >
                  <div className="flex items-center justify-between gap-1.5">
                    <span className="truncate text-[13px] font-medium text-[#2C2116]">
                      {p.name}
                    </span>
                    <div className="flex shrink-0 items-center gap-1">
                      {isGlobal && (
                        <span
                          title="全局默认预设"
                          className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                            "emerald",
                          )}`}
                        >
                          ★ 默认
                        </span>
                      )}
                      {isSession && (
                        <span
                          title="当前篇章已锁定此预设"
                          className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                            "amber",
                          )}`}
                        >
                          📌 本场
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="mt-1 text-[12px] text-[#846E50]">
                    {metaParts.join(" · ")}
                    {(p.promptCount ?? p.prompts.length) > 0
                      ? ` · ${p.promptCount ?? p.prompts.length}槽`
                      : ""}
                    {p.sampling.maxTokens ? ` · ${p.sampling.maxTokens}t` : ""}
                    {(p.regexCount ?? p.regexScripts.length) > 0
                      ? ` · ${p.regexCount ?? p.regexScripts.length}正`
                      : ""}
                  </div>
                  {cls.badges.length > 0 && (
                    <div className="mt-1.5 flex flex-wrap items-center gap-1">
                      {cls.badges.map((badge, bIdx) => (
                        <span
                          key={`${p.id}_b_${bIdx}`}
                          title={badge.title}
                          className={`rounded-full border px-2 py-0.5 text-[11.5px] ${assetBadgeToneClass(
                            badge.tone,
                          )}`}
                        >
                          {badge.label}
                        </span>
                      ))}
                    </div>
                  )}
                </button>
              );
            });
          })()}
        </div>
      </div>

      {/* Right preset editor */}
      {presetDraft ? (
        <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
          {/* Bookish Engraved Sub-Tab Bar (`常用` | `微调`) */}
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[#DECBA8] bg-[#F4E9D6]/65 px-4 pt-2.5">
            <div className="grimoire-subtab-bar border-b-0">
              <button
                type="button"
                onClick={() => setPresetSubTab("basic")}
                className={`grimoire-subtab ${presetSubTab === "basic" ? "active" : ""}`}
              >
                <span className="text-[11.5px]">◆</span>
                常用编排
              </button>
              <button
                type="button"
                onClick={() => setPresetSubTab("tuning")}
                className={`grimoire-subtab ${presetSubTab === "tuning" ? "active" : ""}`}
              >
                <span className="text-[11.5px]">✦</span>
                采样与协议微调
              </button>
              <button
                type="button"
                onClick={() => setPresetSubTab("spreset")}
                className={`grimoire-subtab ${presetSubTab === "spreset" ? "active" : ""}`}
              >
                <span className="text-[11.5px]">✧</span>
                <span>SPreset 扩展</span>
                {presetDraft.spreset && (
                  <span
                    className={`ml-1 inline-block h-1.5 w-1.5 rounded-full ${
                      isSPresetRequestActive(presetDraft) || isSPresetOutputActive(presetDraft)
                        ? "bg-[#9E3B49]"
                        : "bg-[#B8A27E]"
                    }`}
                  />
                )}
              </button>
              <button
                type="button"
                onClick={() => setPresetSubTab("regex")}
                className={`grimoire-subtab ${presetSubTab === "regex" ? "active" : ""}`}
              >
                <span className="text-[11.5px]">※</span>
                <span>
                  预设正则 (
                  {presetDraft.slim
                    ? (presetDraft.regexCount ?? presetDraft.regexScripts.length)
                    : presetDraft.regexScripts.length}
                  )
                </span>
              </button>
            </div>
            <div className="pb-2 text-[12px] font-mono text-[#7C684C]">
              T={formatCleanDecimal(presetDraft.sampling.temperature)} · max=
              {presetDraft.sampling.maxTokens ?? "默认"} · 上下文
              {typeof presetDraft.sampling.contextBudgetTokens === "number" &&
              presetDraft.sampling.contextBudgetTokens > 0
                ? `${Math.round(presetDraft.sampling.contextBudgetTokens / 1000)}k tok`
                : Number.isFinite(presetDraft.sampling.contextBudgetChars)
                  ? `${Math.round(presetDraft.sampling.contextBudgetChars / 1000)}k 字`
                  : "—"}
            </div>
          </div>

          {isSelectedPresetHydrating && (
            <div className="border-b border-[#D8C194] bg-[#FBF4E4] px-4 py-2 text-[12.5px] text-[#7D5B2B]">
              正在按需加载预设完整槽位、正则与脚本内容，加载完成后即可编辑与保存……
            </div>
          )}

          <div
            ref={presetEditorScrollRef}
            className="min-h-0 flex-1 space-y-5 overflow-y-auto p-4"
          >
            {presetSubTab === "basic" ? (
              <>
                {/* Row 1: Preset Name + Output Length Stamps */}
                <div className="grid grid-cols-1 gap-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1.25fr)]">
                  <div>
                    <label className="mb-1 block text-[12.5px] font-medium tracking-[0.03em] text-[#6D5A42]">
                      预设卷名
                    </label>
                    <input
                      className={inputCls}
                      value={presetDraft.name}
                      onChange={(e) => setPresetDraft({ ...presetDraft, name: e.target.value })}
                    />
                  </div>
                  <div>
                    <div className="mb-1 flex items-center justify-between gap-2">
                      <label className="text-[12.5px] font-medium tracking-[0.03em] text-[#6D5A42]">
                        单轮输出上限（Max Tokens）
                      </label>
                      <span className="text-[12px] text-[#8B7455]">
                        思考模型建议 ≥ 8192 防截断
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5">
                      {(
                        [
                          [2048, "短章 2k"],
                          [4096, "标准 4k"],
                          [8192, "长文 8k"],
                          [16384, "超长 16k"],
                        ] as const
                      ).map(([val, lbl]) => {
                        const active = presetDraft.sampling.maxTokens === val;
                        return (
                          <button
                            key={val}
                            type="button"
                            onClick={() =>
                              setPresetDraft({
                                ...presetDraft,
                                sampling: { ...presetDraft.sampling, maxTokens: val },
                              })
                            }
                            className={`grimoire-choice-plate px-2.5 py-1 text-[12.5px] ${
                              active ? "active text-[#7C2432] font-medium" : "text-[#584530]"
                            }`}
                          >
                            {lbl}
                          </button>
                        );
                      })}
                      <input
                        type="number"
                        step="256"
                        min="128"
                        aria-label="自定义 Max Tokens"
                        className={`${inputCls} !w-20 font-mono text-right`}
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
                  </div>
                </div>

                {/* Row 1b: Dedicated Scope Tag / Classification Badges + Bound Cards */}
                {(() => {
                  const draftCls = classifyTheaterPreset(presetDraft, {
                    cards,
                    cardPresetPrefs,
                    sessions,
                    activePresetId,
                  });
                  return (
                    <div className="rounded-[9px] border border-[#E2D2B4] bg-[#FBF6EA]/75 px-3.5 py-2.5 space-y-2">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <label className="text-[12.5px] font-medium tracking-[0.03em] text-[#6D5A42]">
                          专用标记 / 适用范围
                        </label>
                        <div className="flex flex-wrap items-center gap-1.5">
                          {draftCls.badges.map((badge, idx) => (
                            <span
                              key={`draft_badge_${idx}`}
                              title={badge.title}
                              className={`rounded-full border px-2 py-0.5 text-[11.5px] ${assetBadgeToneClass(
                                badge.tone,
                              )}`}
                            >
                              {badge.label}
                            </span>
                          ))}
                        </div>
                      </div>
                      {draftCls.cardBinding.boundCards.length > 0 && (
                        <div className="flex flex-wrap items-center gap-1.5 rounded-[7px] border border-[#9E3B49]/25 bg-[#F8E9E4]/55 px-2.5 py-1.5 text-[12px]">
                          <span className="font-medium text-[#7D2B36]">🔗 已绑定角色卡：</span>
                          {draftCls.cardBinding.boundCards.map((bc) => (
                            <span
                              key={bc.id}
                              className="inline-flex items-center gap-1 rounded-full border border-[#9E3B49]/35 bg-[#FFFDF8] px-2 py-0.5 text-[12px] text-[#7A2A34]"
                            >
                              <span>{bc.name}</span>
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => void handleSetCardBoundPreset(bc.id, null, bc.name)}
                                title={`解除与「${bc.name}」的绑定`}
                                className="text-[12px] opacity-65 hover:opacity-100 cursor-pointer"
                              >
                                ✕
                              </button>
                            </span>
                          ))}
                        </div>
                      )}
                      <div className="flex flex-wrap items-center gap-1.5">
                        <input
                          className={`${inputCls} !max-w-[240px] !py-1 text-[12.5px]`}
                          placeholder={
                            draftCls.effectiveScopeTag
                              ? `留空将自动识别为「${draftCls.effectiveScopeTag}」`
                              : "例如：Gemini专用 / 专卡配套 / 通用"
                          }
                          value={presetDraft.scopeTag ?? ""}
                          onChange={(e) =>
                            setPresetDraft({ ...presetDraft, scopeTag: e.target.value })
                          }
                        />
                        {PRESET_SCOPE_QUICK_OPTIONS.map((opt) => {
                          const active = (presetDraft.scopeTag ?? "").trim() === opt;
                          return (
                            <button
                              key={opt}
                              type="button"
                              onClick={() =>
                                setPresetDraft({
                                  ...presetDraft,
                                  scopeTag: active ? "" : opt,
                                })
                              }
                              className={`rounded-full border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer ${
                                active
                                  ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#862D3A]"
                                  : "border-[#DFCFAF] bg-[#FFFDF8] text-[#6E593F] hover:border-[#C5A265]"
                              }`}
                            >
                              {opt}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  );
                })()}

                {/* Row 2: Tactile Engraved Writing Style Plates */}
                <div className="space-y-2">
                  <div className="grimoire-section-rule">
                    <span>✦</span>
                    <span>文风气质档位（一键调校采样与篇幅）</span>
                  </div>
                  <div className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
                    {(
                      [
                        {
                          label: "克制稳重",
                          sub: "写实紧扣人设 · T 0.75",
                          s: {
                            temperature: 0.75,
                            topP: 0.9,
                            maxTokens: 2048,
                            frequencyPenalty: 0.05,
                            presencePenalty: 0,
                          },
                        },
                        {
                          label: "文采均衡",
                          sub: "轻小说细腻描写 · T 0.95",
                          s: {
                            temperature: 0.95,
                            topP: 0.95,
                            maxTokens: 4096,
                            frequencyPenalty: 0.1,
                            presencePenalty: 0.05,
                          },
                        },
                        {
                          label: "戏剧张力",
                          sub: "强表现力少复读 · T 1.1",
                          s: {
                            temperature: 1.1,
                            topP: 0.95,
                            maxTokens: 4096,
                            frequencyPenalty: 0.18,
                            presencePenalty: 0.12,
                          },
                        },
                        {
                          label: "思考长文",
                          sub: "适配 Gemini / R1 · 8k",
                          s: {
                            temperature: 1.0,
                            topP: 0.95,
                            maxTokens: 8192,
                            contextBudgetChars: 48000,
                            contextBudgetTokens: null,
                            frequencyPenalty: 0,
                            presencePenalty: 0,
                          },
                        },
                      ] as const
                    ).map((p) => {
                      const isMatched =
                        presetDraft.sampling.temperature === p.s.temperature &&
                        presetDraft.sampling.maxTokens === p.s.maxTokens;
                      return (
                        <button
                          key={p.label}
                          type="button"
                          onClick={() =>
                            setPresetDraft({
                              ...presetDraft,
                              sampling: {
                                ...presetDraft.sampling,
                                ...p.s,
                              },
                            })
                          }
                          className={`grimoire-choice-plate px-3 py-2 text-left ${
                            isMatched ? "active" : ""
                          }`}
                        >
                          <div className="flex items-center justify-between gap-1 text-[13px] font-semibold text-[#312316]">
                            <span>{p.label}</span>
                            {isMatched && <span className="text-[12px] text-[#8E3535]">✦</span>}
                          </div>
                          <div className="mt-0.5 text-[12px] text-[#7D684C]">{p.sub}</div>
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Row 3: Prompt Stack */}
                <div>
                  <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2 border-b border-[#DECBA8] pb-2">
                    <div className="min-w-0">
                      <span className="text-[13.5px] font-semibold tracking-[0.04em] text-[#3A2C1D]">
                        ✦ 提示词槽位编排栈
                      </span>
                      <span className="ml-2 text-[12px] text-[#8B7658]">
                        启用 {presetDraft.prompts.filter((p) => p.enabled).length}/
                        {presetDraft.prompts.length} 项 · 策略：
                        {presetDraft.roleMerge === "native"
                          ? "原生多角色（保留 system 破甲）"
                          : presetDraft.roleMerge === "strict_alternating"
                            ? "严格 User/Assistant 交替"
                            : presetDraft.roleMerge === "single_user"
                              ? "合并为单条 User"
                              : "合并相邻同角色（会降级尾部 system）"}
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5">
                      {presetDraft.roleMerge !== "native" && (
                        <GrimoireButton
                          variant="parchment"
                          size="sm"
                          onClick={() => setPresetDraft({ ...presetDraft, roleMerge: "native" })}
                          title="切回原生多角色：保留尾部 system 破甲与独立 assistant 预填锚点"
                        >
                          切原生多角色
                        </GrimoireButton>
                      )}
                      <GrimoireButton
                        variant="parchment"
                        size="sm"
                        onClick={() => addPromptBlock("relative")}
                      >
                        + 系统槽位
                      </GrimoireButton>
                      <GrimoireButton
                        variant="parchment"
                        size="sm"
                        onClick={() => addPromptBlock("depth0")}
                      >
                        + 深度注入 (@D0)
                      </GrimoireButton>
                    </div>
                  </div>

                  {(() => {
                    const isDividerBlock = (blk: TheaterPromptBlock): boolean => {
                      if (blk.marker) return false;
                      const n = blk.name.trim();
                      const emptyBody = !blk.content.trim();
                      return (
                        /^(?:━{2,}|═{2,}|─{2,}|={3,}|-{3,}|📍|【.*】$)/.test(n) ||
                        (emptyBody && n.length > 0 && n.length <= 36)
                      );
                    };
                    const query = promptSearch.trim().toLowerCase();
                    type PromptEntry = { blk: TheaterPromptBlock; idx: number };
                    type PromptGroup = {
                      key: string;
                      title: string;
                      divider?: PromptEntry;
                      items: PromptEntry[];
                    };
                    const groups: PromptGroup[] = [];
                    let current: PromptGroup = {
                      key: "grp_default",
                      title: "基础槽位",
                      items: [],
                    };
                    presetDraft.prompts.forEach((blk, idx) => {
                      if (isDividerBlock(blk) && presetDraft.prompts.length > 14) {
                        if (current.items.length > 0 || current.divider) {
                          groups.push(current);
                        }
                        current = {
                          key: `grp_${blk.id}`,
                          title:
                            blk.name.replace(/^[━═─=\-\s📍]+|[━═─=\-\s]+$/g, "").trim() || blk.name,
                          divider: { blk, idx },
                          items: [],
                        };
                      } else {
                        current.items.push({ blk, idx });
                      }
                    });
                    if (current.items.length > 0 || current.divider) {
                      groups.push(current);
                    }
                    const useGrouped = groups.length > 1;
                    const matchesFilter = (blk: TheaterPromptBlock): boolean => {
                      if (promptEnabledOnly && !blk.enabled) return false;
                      if (!query) return true;
                      return (
                        blk.name.toLowerCase().includes(query) ||
                        blk.role.toLowerCase().includes(query) ||
                        blk.content.toLowerCase().includes(query)
                      );
                    };
                    const toggleGroupEnabled = (entries: PromptEntry[], enableAll: boolean) => {
                      const idSet = new Set(entries.map((e) => e.blk.id));
                      setPresetDraft((prev) =>
                        prev
                          ? {
                              ...prev,
                              prompts: prev.prompts.map((p) =>
                                idSet.has(p.id) && !p.marker ? { ...p, enabled: enableAll } : p,
                              ),
                            }
                          : prev,
                      );
                    };
                    const visibleToggleableEntries = groups
                      .flatMap((grp) => grp.items)
                      .filter(({ blk }) => !blk.marker && matchesFilter(blk));
                    const showBatchFilterButtons =
                      (Boolean(query) || promptEnabledOnly || !useGrouped) &&
                      visibleToggleableEntries.length > 0;
                    const enabledList = presetDraft.prompts.filter((p) => p.enabled);
                    const sysCnt = enabledList.filter((p) => p.role === "system").length;
                    const usrCnt = enabledList.filter((p) => p.role === "user").length;
                    const astCnt = enabledList.filter((p) => p.role === "assistant").length;

                    return (
                      <>
                        {/* Search & Enabled-Only Filter Bar */}
                        <div className="mb-2 flex flex-wrap items-center gap-2">
                          <input
                            type="text"
                            className={`${inputCls} !w-56 flex-1 min-w-[160px]`}
                            placeholder="搜索槽位名称 / 文本 / 角色…"
                            value={promptSearch}
                            onChange={(e) => setPromptSearch(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === "Escape" && promptSearch) {
                                e.preventDefault();
                                e.stopPropagation();
                                setPromptSearch("");
                              }
                            }}
                          />
                          <button
                            type="button"
                            onClick={() => setPromptEnabledOnly((v) => !v)}
                            className={`grimoire-choice-plate px-2.5 py-1 text-[12.5px] cursor-pointer ${
                              promptEnabledOnly
                                ? "active text-[#7C2432] font-medium"
                                : "text-[#584530]"
                            }`}
                          >
                            {promptEnabledOnly ? "● 仅看已启用" : "○ 仅看已启用"}
                          </button>
                          {showBatchFilterButtons && (
                            <div className="flex items-center gap-1.5 text-[12px]">
                              <button
                                type="button"
                                disabled={visibleToggleableEntries.every((e) => e.blk.enabled)}
                                onClick={() => toggleGroupEnabled(visibleToggleableEntries, true)}
                                className="text-[#38487E] hover:underline disabled:opacity-40 disabled:no-underline cursor-pointer disabled:cursor-not-allowed"
                              >
                                筛选全开
                              </button>
                              <span className="text-[#C5A265]/60">·</span>
                              <button
                                type="button"
                                disabled={visibleToggleableEntries.every((e) => !e.blk.enabled)}
                                onClick={() => toggleGroupEnabled(visibleToggleableEntries, false)}
                                className="text-[#8A4A36] hover:underline disabled:opacity-40 disabled:no-underline cursor-pointer disabled:cursor-not-allowed"
                              >
                                筛选全关
                              </button>
                            </div>
                          )}
                          <span className="text-[12px] font-mono text-[#7D684A]">
                            sys {sysCnt} · usr {usrCnt} · ast {astCnt}
                          </span>
                        </div>

                        <div className="space-y-2">
                          {groups.map((grp) => {
                            const visibleItems = grp.items.filter(({ blk }) => matchesFilter(blk));
                          if (query && visibleItems.length === 0) return null;
                          if (promptEnabledOnly && visibleItems.length === 0) return null;
                          const enabledInGroup = grp.items.filter((e) => e.blk.enabled).length;
                          const isCollapsed =
                            useGrouped && !query && Boolean(collapsedPromptGroups[grp.key]);

                          return (
                            <div
                              key={grp.key}
                              className="rounded-lg border border-[#DFCEAE] overflow-hidden"
                            >
                              {useGrouped && (
                                <div className="flex items-center justify-between gap-2 bg-[#F4EBD7]/85 px-3 py-2 text-[12.5px] text-[#5C4426]">
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setCollapsedPromptGroups((prev) => ({
                                        ...prev,
                                        [grp.key]: !prev[grp.key],
                                      }))
                                    }
                                    className="flex min-w-0 flex-1 items-center gap-1.5 text-left font-medium hover:text-[#7C2432] cursor-pointer"
                                  >
                                    <span className="shrink-0 text-[11.5px] text-[#8E6F42]">
                                      {isCollapsed ? "▸" : "▾"}
                                    </span>
                                    <span className="truncate">{grp.title}</span>
                                    <span className="shrink-0 font-mono text-[11.5px] text-[#8A7557]">
                                      ({enabledInGroup}/{grp.items.length})
                                    </span>
                                  </button>
                                  {grp.items.some((e) => !e.blk.marker) && (
                                    <div className="flex shrink-0 items-center gap-1.5 text-[12px]">
                                      <button
                                        type="button"
                                        onClick={() => toggleGroupEnabled(grp.items, true)}
                                        className="text-[#38487E] hover:underline cursor-pointer"
                                      >
                                        整组开
                                      </button>
                                      <span className="text-[#C5A265]/60">·</span>
                                      <button
                                        type="button"
                                        onClick={() => toggleGroupEnabled(grp.items, false)}
                                        className="text-[#8A4A36] hover:underline cursor-pointer"
                                      >
                                        整组关
                                      </button>
                                    </div>
                                  )}
                                </div>
                              )}
                              {!isCollapsed && (
                                <div className="divide-y divide-[#E4D5B8]/80">
                                  {visibleItems.map(({ blk, idx }) => {
                                    const expanded = expandedBlockId === blk.id;
                                    return (
                                      <div
                                        key={blk.id}
                                        className={`transition-colors ${
                                          blk.enabled
                                            ? "bg-[#FCF8EE]/65 hover:bg-[#F5EBD7]/55"
                                            : "bg-[#F3EBDC]/45 opacity-60"
                                        }`}
                                      >
                                        <div className="flex items-center gap-2.5 px-2.5 py-2">
                                          <GrimoireCheckbox
                                            checked={blk.enabled}
                                            ariaLabel={`启用或停用槽位 ${blk.name}`}
                                            onChange={(next) =>
                                              updatePromptBlock(blk.id, { enabled: next })
                                            }
                                          />
                                          <span className="w-6 shrink-0 font-mono text-[11.5px] text-[#9A8362]">
                                            {String(idx + 1).padStart(2, "0")}
                                          </span>
                                          <span
                                            className={`shrink-0 text-[12px] tracking-[0.04em] ${
                                              blk.role === "assistant"
                                                ? "text-[#8A3030]"
                                                : blk.role === "user"
                                                  ? "text-[#7A5726]"
                                                  : "text-[#6D5A42]"
                                            }`}
                                          >
                                            〔{ROLE_LABEL[blk.role]}〕
                                          </span>
                                          <button
                                            type="button"
                                            onClick={() =>
                                              setExpandedBlockId(expanded ? null : blk.id)
                                            }
                                            className="min-w-0 flex-1 truncate text-left text-[13px] font-medium text-[#2F2418] cursor-pointer"
                                          >
                                            {blk.name}
                                          </button>
                                          {blk.marker && (
                                            <span className="shrink-0 text-[11.5px] italic text-[#8D7657]">
                                              〔动态锚点〕
                                            </span>
                                          )}
                                          {blk.injectionPosition === "in_chat" && (
                                            <span className="grimoire-stamp shrink-0 font-mono">
                                              @D{blk.injectionDepth}
                                            </span>
                                          )}
                                          <div className="flex items-center gap-0.5 text-[12px]">
                                            <button
                                              type="button"
                                              onClick={() => movePromptBlock(idx, -1)}
                                              disabled={idx === 0}
                                              className="rounded px-1.5 py-0.5 text-[#6D5A42] hover:bg-[#EFE2CA] disabled:opacity-30 cursor-pointer"
                                              title="上移"
                                            >
                                              ↑
                                            </button>
                                            <button
                                              type="button"
                                              onClick={() => movePromptBlock(idx, 1)}
                                              disabled={idx === presetDraft.prompts.length - 1}
                                              className="rounded px-1.5 py-0.5 text-[#6D5A42] hover:bg-[#EFE2CA] disabled:opacity-30 cursor-pointer"
                                              title="下移"
                                            >
                                              ↓
                                            </button>
                                            <button
                                              type="button"
                                              onClick={() =>
                                                setExpandedBlockId(expanded ? null : blk.id)
                                              }
                                              className="rounded px-1.5 py-0.5 text-[#6D5A42] hover:bg-[#EFE2CA] cursor-pointer"
                                            >
                                              {expanded ? "收起" : "编辑"}
                                            </button>
                                            {!blk.marker && (
                                              <button
                                                type="button"
                                                onClick={() => deletePromptBlock(blk.id)}
                                                className="rounded px-1.5 py-0.5 text-[#9B3B3B] hover:bg-[#F5E0DC] cursor-pointer"
                                                title="删除槽位"
                                              >
                                                ✕
                                              </button>
                                            )}
                                          </div>
                                        </div>

                                        {expanded && (
                                          <div className="space-y-2.5 border-t border-[#ECE0C8] bg-[#FAF4E8]/70 p-3">
                                            <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                                              <div className="col-span-2">
                                                <label className="text-[12.5px] font-medium text-[#7A664C]">
                                                  槽位名称
                                                </label>
                                                <input
                                                  className={inputCls}
                                                  value={blk.name}
                                                  onChange={(e) =>
                                                    updatePromptBlock(blk.id, {
                                                      name: e.target.value,
                                                    })
                                                  }
                                                />
                                              </div>
                                              <div>
                                                <label className="text-[12.5px] font-medium text-[#7A664C]">
                                                  角色 (Role)
                                                </label>
                                                <Select
                                                  tone={selectTone}
                                                  size="sm"
                                                  aria-label="槽位角色"
                                                  value={blk.role}
                                                  onChange={(val) =>
                                                    updatePromptBlock(blk.id, {
                                                      role: val as TheaterPromptRole,
                                                    })
                                                  }
                                                  options={[
                                                    { value: "system", label: "system" },
                                                    { value: "user", label: "user" },
                                                    { value: "assistant", label: "assistant" },
                                                  ]}
                                                />
                                              </div>
                                              <div>
                                                <label className="text-[12.5px] font-medium text-[#7A664C]">
                                                  注入方式
                                                </label>
                                                <Select
                                                  tone={selectTone}
                                                  size="sm"
                                                  aria-label="槽位注入方式"
                                                  value={blk.injectionPosition}
                                                  onChange={(val) =>
                                                    updatePromptBlock(blk.id, {
                                                      injectionPosition:
                                                        val as TheaterInjectionPosition,
                                                    })
                                                  }
                                                  options={[
                                                    { value: "relative", label: "相对顺序" },
                                                    {
                                                      value: "in_chat",
                                                      label: "对话内深度 (@D)",
                                                    },
                                                  ]}
                                                />
                                              </div>
                                            </div>

                                            {blk.injectionPosition === "in_chat" && (
                                              <div className="grid grid-cols-2 gap-2.5 sm:w-1/2">
                                                <div>
                                                  <label className="text-[12.5px] font-medium text-[#7A664C]">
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
                                                        injectionDepth: Math.max(
                                                          0,
                                                          Number(e.target.value) || 0,
                                                        ),
                                                      })
                                                    }
                                                  />
                                                </div>
                                                <div>
                                                  <label className="text-[12.5px] font-medium text-[#7A664C]">
                                                    同深度排序 Order
                                                  </label>
                                                  <input
                                                    type="number"
                                                    className={inputCls}
                                                    value={blk.injectionOrder}
                                                    onChange={(e) =>
                                                      updatePromptBlock(blk.id, {
                                                        injectionOrder:
                                                          Number(e.target.value) || 100,
                                                      })
                                                    }
                                                  />
                                                </div>
                                              </div>
                                            )}

                                            {(!blk.marker || blk.identifier === "postHistory") && (
                                              <div>
                                                <div className="mb-1 flex items-center justify-between gap-2 text-[12px] text-[#7A664C]">
                                                  <label className="font-medium">
                                                    槽位文本（支持 {"{{char}}"}、{"{{user}}"}、
                                                    {"{{setvar::k::v}}"}、{"{{getvar::k}}"}）
                                                  </label>
                                                  <div className="flex items-center gap-2 shrink-0">
                                                    <span>{blk.content.length} 字</span>
                                                    <button
                                                      type="button"
                                                      onClick={() => setProseMonoMode((v) => !v)}
                                                      title={
                                                        proseMonoMode
                                                          ? "切换为正文无衬线字体"
                                                          : "切换为等宽字体（适合查看 EJS/模板语法）"
                                                      }
                                                      className={`rounded border px-2 py-0.5 text-[12px] transition-colors cursor-pointer ${
                                                        proseMonoMode
                                                          ? isDarkCodex
                                                            ? "border-[#D8B986]/55 bg-[#D8B986]/16 text-[#F3DFB8]"
                                                            : "border-[#8E3535]/55 bg-[#F5E1DC] text-[#7D2828]"
                                                          : isDarkCodex
                                                            ? "border-white/15 bg-white/5 text-[#9CA3AF] hover:text-[#E5E7EB]"
                                                            : "border-[#D6C3A0] bg-[#FAF4E8] text-[#6E5C45] hover:text-[#3A2C1D]"
                                                      }`}
                                                    >
                                                      {proseMonoMode ? "等宽" : "正文"}
                                                    </button>
                                                  </div>
                                                </div>
                                                <textarea
                                                  ref={presetBlockTextareaRef}
                                                  rows={8}
                                                  className={`${proseTextareaCls} min-h-[160px] resize-y`}
                                                  placeholder="输入该槽位的系统提示词、文风要求或后置约束……"
                                                  value={blk.content}
                                                  onScroll={(e) => {
                                                    if (selectedPresetId) {
                                                      presetBlockScrollMapRef.current.set(
                                                        `${selectedPresetId}:${blk.id}`,
                                                        e.currentTarget.scrollTop,
                                                      );
                                                    }
                                                  }}
                                                  onChange={(e) =>
                                                    updatePromptBlock(blk.id, {
                                                      content: e.target.value,
                                                    })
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
                              )}
                            </div>
                          );
                        })}
                        </div>
                      </>
                    );
                  })()}
                </div>
              </>
            ) : presetSubTab === "tuning" ? (
              /* Tuning Tab: Clean Two-Column Archival Ledger (Sampling | Protocol & Worldbook) */
              <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
                {/* Column A: Sampling & Context */}
                <div className="space-y-3.5">
                  <div className="grimoire-section-rule">
                    <span>I</span>
                    <span>采样与上下文预算</span>
                  </div>
                  <div className="grid grid-cols-2 gap-3.5">
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        Temperature
                      </label>
                      <input
                        type="number"
                        step="0.05"
                        min="0"
                        max="2"
                        className={`${inputCls} font-mono`}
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
                      <div className="mt-0.5 text-[11.5px] text-[#8D7759]">0~2 · 推荐 0.8~1.1</div>
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">Top-P</label>
                      <input
                        type="number"
                        step="0.02"
                        min="0"
                        max="1"
                        className={`${inputCls} font-mono`}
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
                      <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                        0~1 · 推荐 0.90~0.95
                      </div>
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        Freq Penalty
                      </label>
                      <input
                        type="number"
                        step="0.05"
                        min="-2"
                        max="2"
                        className={`${inputCls} font-mono`}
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
                      <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                        -2~2 · 轻度去复读 0~0.3
                      </div>
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        Pres Penalty
                      </label>
                      <input
                        type="number"
                        step="0.05"
                        min="-2"
                        max="2"
                        className={`${inputCls} font-mono`}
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
                      <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                        -2~2 · 鼓励新情节 0~0.25
                      </div>
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        上下文字符预算
                      </label>
                      <input
                        type="number"
                        step="2000"
                        min="4000"
                        className={`${inputCls} font-mono`}
                        value={presetDraft.sampling.contextBudgetChars}
                        onChange={(e) =>
                          setPresetDraft({
                            ...presetDraft,
                            sampling: {
                              ...presetDraft.sampling,
                              contextBudgetChars: Math.max(4000, Number(e.target.value) || 24000),
                              contextBudgetTokens: null,
                            },
                          })
                        }
                      />
                      <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                        省流 16k · 常规 24k~36k · 长记忆 60k+（编辑后自动清空下方 Token 覆盖）
                      </div>
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        上下文 Token 上限（可选）
                      </label>
                      <input
                        type="number"
                        step="1000"
                        min="1000"
                        placeholder="自动按字符估算"
                        className={`${inputCls} font-mono`}
                        value={presetDraft.sampling.contextBudgetTokens ?? ""}
                        onChange={(e) =>
                          setPresetDraft({
                            ...presetDraft,
                            sampling: {
                              ...presetDraft.sampling,
                              contextBudgetTokens: parseOptionalInt(e.target.value),
                            },
                          })
                        }
                      />
                      <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                        直设真实 Token 预算（如 16000 / 32000 / 64000），优先于字符估算
                      </div>
                    </div>
                  </div>
                </div>

                {/* Column B: Protocol & Worldbook Budgets */}
                <div className="space-y-3.5">
                  <div className="grimoire-section-rule">
                    <span>II</span>
                    <span>协议兼容与世界书预算</span>
                  </div>
                  <div className="space-y-3">
                    <div>
                      <label className="mb-0.5 block text-[12.5px] font-medium text-[#6B573F]">
                        演出输出协议
                      </label>
                      <Select
                        tone={selectTone}
                        size="sm"
                        aria-label="演出输出协议"
                        value={presetDraft.outputMode}
                        onChange={(val) =>
                          setPresetDraft({
                            ...presetDraft,
                            outputMode: val as TheaterOutputProtocolMode,
                          })
                        }
                        options={[
                          {
                            value: "direct_narrative",
                            label: "叙事直出 + 尾部舞台标签（推荐酒馆卡）",
                          },
                          {
                            value: "director_ndjson",
                            label: "视觉小说导演（严格 NDJSON 多节拍）",
                          },
                        ]}
                      />
                    </div>
                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                      <div>
                        <label className="mb-0.5 block text-[12.5px] font-medium text-[#6B573F]">
                          消息角色合并策略
                        </label>
                        <Select
                          tone={selectTone}
                          size="sm"
                          aria-label="消息角色合并策略"
                          value={presetDraft.roleMerge}
                          onChange={(val) =>
                            setPresetDraft({
                              ...presetDraft,
                              roleMerge: val as TheaterRoleMergeStrategy,
                            })
                          }
                          options={[
                            {
                              value: "native",
                              label: "保持原生多角色（推荐 OpenAI / DeepSeek，保留尾部 system 破甲）",
                            },
                            {
                              value: "merge_consecutive",
                              label: "合并相邻同角色（会降级尾部 system 为 user）",
                            },
                            { value: "strict_alternating", label: "严格 User/Assistant 交替" },
                            { value: "single_user", label: "合并为单条 User（纯单消息兼容）" },
                          ]}
                        />
                      </div>
                      <div>
                        <label className="mb-0.5 block text-[12.5px] font-medium text-[#6B573F]">
                          末尾预填（Prefill）
                        </label>
                        <Select
                          tone={selectTone}
                          size="sm"
                          aria-label="末尾预填模式"
                          value={presetDraft.prefillMode}
                          onChange={(val) =>
                            setPresetDraft({
                              ...presetDraft,
                              prefillMode: val as TheaterPrefillMode,
                            })
                          }
                          options={[
                            { value: "disabled", label: "关闭预填" },
                            { value: "assistant_message", label: "尾部 Assistant 预填" },
                            { value: "fallback_user_hint", label: "兼容：尾部续写引导" },
                          ]}
                        />
                      </div>
                    </div>

                    {presetDraft.prefillMode !== "disabled" && (
                      <div>
                        <label className="mb-0.5 block text-[12.5px] font-medium text-[#6B573F]">
                          预填内容（支持 {"{{char}}"} / {"{{user}}"} 等 CBS 宏）
                        </label>
                        <textarea
                          rows={2}
                          className="grimoire-ledger-area"
                          placeholder="例如：在微凉的暮色里，"
                          value={presetDraft.assistantPrefill}
                          onChange={(e) =>
                            setPresetDraft({ ...presetDraft, assistantPrefill: e.target.value })
                          }
                        />
                      </div>
                    )}

                    <div className="grid grid-cols-3 gap-2.5">
                      <div>
                        <label className="text-[12.5px] font-medium text-[#6B573F]">
                          世界书条数
                        </label>
                        <input
                          type="number"
                          min="1"
                          max="120"
                          className={`${inputCls} font-mono`}
                          value={presetDraft.lorebookMaxEntries}
                          onChange={(e) =>
                            setPresetDraft({
                              ...presetDraft,
                              lorebookMaxEntries: Math.max(1, Number(e.target.value) || 32),
                            })
                          }
                        />
                      </div>
                      <div>
                        <label className="text-[12.5px] font-medium text-[#6B573F]">
                          世界书字数
                        </label>
                        <input
                          type="number"
                          step="400"
                          min="400"
                          className={`${inputCls} font-mono`}
                          value={presetDraft.lorebookMaxChars}
                          onChange={(e) =>
                            setPresetDraft({
                              ...presetDraft,
                              lorebookMaxChars: Math.max(400, Number(e.target.value) || 24000),
                            })
                          }
                        />
                      </div>
                      <div>
                        <label className="text-[12.5px] font-medium text-[#6B573F]">递归层数</label>
                        <input
                          type="number"
                          min="0"
                          max="4"
                          className={`${inputCls} font-mono`}
                          value={presetDraft.lorebookRecursiveDepth}
                          onChange={(e) =>
                            setPresetDraft({
                              ...presetDraft,
                              lorebookRecursiveDepth: Math.max(
                                0,
                                Math.min(4, Number(e.target.value) || 0),
                              ),
                            })
                          }
                        />
                      </div>
                    </div>
                  </div>
                </div>

                {/* Explicit Prompt-Assembly Capabilities (`PresetPromptCapabilities`) */}
                <div className="lg:col-span-2 rounded-[9px] border border-[#DECBA8] bg-[#FBF6EA]/85 p-3.5 space-y-2.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[12.5px] text-[#8E3535]">✦</span>
                      <span className="text-[13px] font-semibold tracking-[0.04em] text-[#3A2C1D]">
                        底层组装策略（显式能力开关）
                      </span>
                      <span className="rounded-full border border-[#D4BF99] bg-[#F4EBD7] px-2 py-0.5 text-[11.5px] text-[#7A6347]">
                        {presetDraft.capabilities
                          ? "已自定义策略"
                          : presetDraft.builtin
                            ? "跟随内置预设默认"
                            : "跟随外部预设默认"}
                      </span>
                    </div>
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      disabled={!presetDraft.capabilities}
                      onClick={() =>
                        setPresetDraft({
                          ...presetDraft,
                          capabilities: null,
                        })
                      }
                    >
                      恢复默认策略
                    </GrimoireButton>
                  </div>
                  {(() => {
                    const effectiveCaps = resolveEffectivePresetCapabilities(presetDraft);
                    const updateCap = (
                      key: keyof TheaterPresetPromptCapabilities,
                      checked: boolean,
                    ) => {
                      setPresetDraft({
                        ...presetDraft,
                        capabilities: {
                          ...effectiveCaps,
                          [key]: checked,
                        },
                      });
                    };
                    const capItems: Array<{
                      key: keyof TheaterPresetPromptCapabilities;
                      label: string;
                      hint: string;
                    }> = [
                      {
                        key: "injectStageProtocol",
                        label: "注入舞台演出标签与氛围指令",
                        hint: "控制 # 舞台直出协议、@D1 舞台状态与续写锚点注入",
                      },
                      {
                        key: "wrapMarkerHeaders",
                        label: "自动包裹中文槽位标题",
                        hint: "为角色档案、世界观设定等动态锚点补充中文 Markdown 标题",
                      },
                      {
                        key: "preferRawHistory",
                        label: "历史上下文保留原始标签",
                        hint: "优先回传 rawOutput 原始文本（外部酒馆预设/思维链卡推荐开启）",
                      },
                      {
                        key: "sinkDynamicLoreToTail",
                        label: "动态绿灯世界书沉底至 @D1 保缓存",
                        hint: "将非常驻关键词触发词条沉底至对话尾部，提高前缀 KV Cache 命中率",
                      },
                    ];
                    return (
                      <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                        {capItems.map((item) => (
                          <label
                            key={item.key}
                            className="flex items-start gap-2 rounded-[7px] border border-[#E5D6B8]/85 bg-[#FFFDF8]/90 px-2.5 py-2 cursor-pointer hover:border-[#C8AD7E] transition-colors"
                          >
                            <GrimoireCheckbox
                              checked={effectiveCaps[item.key]}
                              onChange={(checked) => updateCap(item.key, checked)}
                              ariaLabel={item.label}
                              className="mt-0.5 shrink-0"
                            />
                            <div className="min-w-0">
                              <div className="text-[12.5px] font-medium text-[#2F2317]">
                                {item.label}
                              </div>
                              <div className="mt-0.5 text-[12px] leading-snug text-[#846E50]">
                                {item.hint}
                              </div>
                            </div>
                          </label>
                        ))}
                      </div>
                    );
                  })()}
                </div>
              </div>
            ) : presetSubTab === "spreset" ? (
              /* ── SUB-TAB 3: SPRESET EXTENSION & ISOLATED STORAGE ─────────── */
              <div className="space-y-4">
                {!presetDraft.spreset ? (
                  <div className="rounded-[10px] border border-[#DECBA8] bg-[#FBF6EA]/90 p-5 text-center space-y-2.5">
                    <div className="text-[13.5px] font-medium text-[#3A2B1D]">
                      当前预设未包含 <code className="font-mono text-[12.5px]">extensions.SPreset</code> 扩展
                    </div>
                    <p className="mx-auto max-w-lg text-[12.5px] leading-relaxed text-[#7A6448]">
                      本预设仅使用原生提示词槽位与正则脚本，运行期零沙盒开销。若导入包含 SPreset（如喵赛亚
                      <code className="font-mono text-[12px]"> Meowssiah</code>）的酒馆预设 JSON，系统会自动识别请求终审脚本、虚拟工具绑定与流式输出格式化器。
                    </p>
                    <div className="pt-1">
                      <GrimoireButton
                        variant="parchment"
                        size="sm"
                        onClick={() =>
                          setPresetDraft({
                            ...presetDraft,
                            spresetEnabled: true,
                            spreset: createEmptySPresetConfig(),
                          })
                        }
                      >
                        + 手动初始化空 SPreset 配置
                      </GrimoireButton>
                    </div>
                  </div>
                ) : (
                  (() => {
                    const sp = presetDraft.spreset;
                    const masterEnabled = presetDraft.spresetEnabled !== false;
                    const toolEntries = Object.entries(sp.toolBindings ?? {});
                    const hasCatGodConfig =
                      "CatGod_Oracle_State" in presetStorageEntries ||
                      "soliumbra_reply" in (sp.toolBindings ?? {}) ||
                      toolEntries.some(([, t]) => t.name === "soliumbra_reply");
                    let catGodState: {
                      mode?: string;
                      deepThink?: boolean;
                      chat?: { autoReturn?: boolean };
                    } = { mode: "theater", deepThink: false, chat: { autoReturn: true } };
                    if (presetStorageEntries.CatGod_Oracle_State) {
                      try {
                        const parsed = JSON.parse(presetStorageEntries.CatGod_Oracle_State);
                        if (parsed && typeof parsed === "object") {
                          catGodState = {
                            mode: typeof parsed.mode === "string" ? parsed.mode : "theater",
                            deepThink: Boolean(parsed.deepThink),
                            chat: {
                              autoReturn:
                                parsed.chat && typeof parsed.chat.autoReturn === "boolean"
                                  ? parsed.chat.autoReturn
                                  : true,
                            },
                          };
                        }
                      } catch {
                        // keep fallback
                      }
                    }
                    const updateSP = (patch: Partial<TheaterSPresetConfig>) => {
                      setPresetDraft({
                        ...presetDraft,
                        spreset: { ...sp, ...patch },
                      });
                    };
                    return (
                      <>
                        {/* Master Switch */}
                        <div className="flex flex-wrap items-center justify-between gap-3 rounded-[10px] border border-[#D8C19A] bg-[#F7EEDC]/90 px-4 py-3">
                          <div className="flex items-start gap-2.5">
                            <GrimoireCheckbox
                              checked={masterEnabled}
                              onChange={(checked) =>
                                setPresetDraft({ ...presetDraft, spresetEnabled: checked })
                              }
                              ariaLabel="启用 SPreset 扩展管线"
                              className="mt-0.5 shrink-0"
                            />
                            <div>
                              <div className="flex items-center gap-2 text-[13.5px] font-medium text-[#2F2317]">
                                <span>启用 SPreset 隔离管线</span>
                                <span
                                  className={`rounded-full px-2 py-0.5 text-[11.5px] font-medium ${
                                    masterEnabled
                                      ? "bg-[#9E3B49]/12 text-[#862D3A]"
                                      : "bg-[#E7DAC2] text-[#7A6448]"
                                  }`}
                                >
                                  {masterEnabled ? "隔离沙盒生效" : "已旁路"}
                                </span>
                              </div>
                              <div className="mt-0.5 text-[12px] text-[#755F44]">
                                所有脚本仅在跨源隔离沙盒（<code className="font-mono text-[12px]">elaina-sandbox</code>）中按需执行，不注入宿主 DOM，不加载远程 URL；关闭后立即回退为原生纯槽位拼装（记得点击「保存卷轴修改」生效）。
                              </div>
                            </div>
                          </div>
                          {presetDirty && (
                            <div className="flex items-center gap-2 shrink-0">
                              <span className="rounded-full border border-[#C67B5C]/55 bg-[#FBF0EA] px-2 py-0.5 text-[12px] font-medium text-[#8C3726]">
                                有未保存改动
                              </span>
                              <GrimoireButton
                                variant="seal"
                                size="xs"
                                disabled={busy || isSelectedPresetHydrating}
                                onClick={() => void handleSavePreset()}
                              >
                                立即保存
                              </GrimoireButton>
                            </div>
                          )}
                        </div>

                        {/* 4 Module Cards */}
                        <div
                          className={`grid grid-cols-1 gap-3 lg:grid-cols-2 transition-opacity ${
                            masterEnabled ? "opacity-100" : "opacity-55"
                          }`}
                        >
                          {/* 1. FinalRequestProcessing */}
                          <div className="rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] p-3.5 space-y-2">
                            <div className="flex items-center justify-between gap-2">
                              <div className="flex items-center gap-2">
                                <GrimoireCheckbox
                                  checked={Boolean(sp.finalRequestProcessing?.enabled)}
                                  onChange={(checked) =>
                                    updateSP({
                                      finalRequestProcessing: {
                                        ...(sp.finalRequestProcessing ?? {
                                          enabled: false,
                                          script: "",
                                        }),
                                        enabled: checked,
                                      },
                                    })
                                  }
                                  ariaLabel="启用 FinalRequestProcessing"
                                />
                                <span className="text-[13px] font-medium text-[#2F2317]">
                                  请求终审脚本 (FinalRequestProcessing)
                                </span>
                              </div>
                              <span className="rounded bg-[#F3E9D6] px-2 py-0.5 font-mono text-[11.5px] text-[#7A6347]">
                                {formatByteSize(sp.finalRequestProcessing?.script)}
                              </span>
                            </div>
                            <p className="text-[12px] leading-relaxed text-[#7A6448]">
                              在发包前改写 <code className="font-mono">messages[]</code>、注入虚拟工具声明、思维签名与路由参数。
                            </p>
                            {sp.finalRequestProcessing?.script?.trim() ? (
                              <button
                                type="button"
                                onClick={() =>
                                  setExpandedSpresetScript((cur) =>
                                    cur === "finalRequest" ? null : "finalRequest",
                                  )
                                }
                                className="text-[12px] text-[#38487E] hover:underline cursor-pointer"
                              >
                                {expandedSpresetScript === "finalRequest"
                                  ? "收起脚本源码 ▲"
                                  : "检视脚本源码（只读）▾"}
                              </button>
                            ) : (
                              <div className="text-[12px] text-[#9A8569]">未配置脚本</div>
                            )}
                            {expandedSpresetScript === "finalRequest" && (
                              <pre className="max-h-56 overflow-auto rounded border border-[#E5D6B8] bg-[#FAF4E8] p-2.5 font-mono text-[12px] leading-relaxed text-[#3B2E20]">
                                {sp.finalRequestProcessing?.script}
                              </pre>
                            )}
                          </div>

                          {/* 2. ToolBindings */}
                          <div className="rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] p-3.5 space-y-2">
                            <div className="flex items-center justify-between gap-2">
                              <span className="text-[13px] font-medium text-[#2F2317]">
                                虚拟工具绑定 (ToolBindings)
                              </span>
                              <span className="rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                                {toolEntries.filter(([, t]) => t.enabled).length} /{" "}
                                {toolEntries.length} 启用
                              </span>
                            </div>
                            {toolEntries.length === 0 ? (
                              <p className="text-[12px] text-[#8E795D]">
                                当前预设未声明静态 ToolBindings（脚本仍可在请求终审阶段动态注入工具）。
                              </p>
                            ) : (
                              <div className="space-y-1.5">
                                {toolEntries.map(([name, tool]) => {
                                  const paramObj =
                                    tool.parameters &&
                                    typeof tool.parameters === "object" &&
                                    "properties" in tool.parameters &&
                                    tool.parameters.properties &&
                                    typeof tool.parameters.properties === "object"
                                      ? Object.keys(
                                          tool.parameters.properties as Record<string, unknown>,
                                        )
                                      : [];
                                  return (
                                    <div
                                      key={name}
                                      className="rounded border border-[#EAE0CC] bg-[#FAF5EA]/80 px-2.5 py-2"
                                    >
                                      <div className="flex items-center justify-between gap-2">
                                        <div className="flex items-center gap-2 min-w-0">
                                          <GrimoireCheckbox
                                            checked={Boolean(tool.enabled)}
                                            onChange={(checked) =>
                                              updateSP({
                                                toolBindings: {
                                                  ...sp.toolBindings,
                                                  [name]: { ...tool, enabled: checked },
                                                },
                                              })
                                            }
                                            ariaLabel={`启用工具 ${name}`}
                                          />
                                          <code className="truncate font-mono text-[12.5px] font-semibold text-[#38487E]">
                                            {tool.name || name}
                                          </code>
                                        </div>
                                        {paramObj.length > 0 && (
                                          <span className="shrink-0 font-mono text-[11.5px] text-[#7D694D]">
                                            {paramObj.length} 字段
                                          </span>
                                        )}
                                      </div>
                                      {paramObj.length > 0 && (
                                        <div className="mt-1 truncate font-mono text-[11.5px] text-[#877155]">
                                          参数：{paramObj.join(", ")}
                                        </div>
                                      )}
                                    </div>
                                  );
                                })}
                              </div>
                            )}
                          </div>

                          {/* 3. OutputPreprocessing */}
                          <div className="rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] p-3.5 space-y-2">
                            <div className="flex items-center justify-between gap-2">
                              <div className="flex items-center gap-2">
                                <GrimoireCheckbox
                                  checked={Boolean(sp.outputPreprocessing?.enabled)}
                                  onChange={(checked) =>
                                    updateSP({
                                      outputPreprocessing: {
                                        ...sp.outputPreprocessing,
                                        enabled: checked,
                                      },
                                    })
                                  }
                                  ariaLabel="启用 OutputPreprocessing"
                                />
                                <span className="text-[13px] font-medium text-[#2F2317]">
                                  输出预处理与工具流格式化 (OutputPreprocessing)
                                </span>
                              </div>
                              <span className="rounded bg-[#F3E9D6] px-2 py-0.5 font-mono text-[11.5px] text-[#7A6347]">
                                {formatByteSize(sp.outputPreprocessing?.toolCallFormatter?.script)}{" "}
                                / {formatByteSize(sp.outputPreprocessing?.script)}
                              </span>
                            </div>
                            <div className="flex flex-wrap items-center gap-4 text-[12.5px] text-[#5C4934]">
                              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                                <GrimoireCheckbox
                                  checked={Boolean(sp.outputPreprocessing?.consumeToolCalls)}
                                  onChange={(checked) =>
                                    updateSP({
                                      outputPreprocessing: {
                                        ...sp.outputPreprocessing,
                                        consumeToolCalls: checked,
                                      },
                                    })
                                  }
                                  ariaLabel="消费工具调用为正文"
                                />
                                <span>消费 tool_calls</span>
                              </label>
                              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                                <GrimoireCheckbox
                                  checked={Boolean(
                                    sp.outputPreprocessing?.toolCallFormatter?.enabled,
                                  )}
                                  onChange={(checked) =>
                                    updateSP({
                                      outputPreprocessing: {
                                        ...sp.outputPreprocessing,
                                        toolCallFormatter: {
                                          ...(sp.outputPreprocessing?.toolCallFormatter ?? {
                                            enabled: false,
                                            script: "",
                                          }),
                                          enabled: checked,
                                        },
                                      },
                                    })
                                  }
                                  ariaLabel="启用 toolCallFormatter"
                                />
                                <span>启用 toolCallFormatter</span>
                              </label>
                            </div>
                            <div className="flex flex-wrap items-center gap-3 text-[12px]">
                              {sp.outputPreprocessing?.toolCallFormatter?.script?.trim() && (
                                <button
                                  type="button"
                                  onClick={() =>
                                    setExpandedSpresetScript((cur) =>
                                      cur === "toolFormatter" ? null : "toolFormatter",
                                    )
                                  }
                                  className="text-[#38487E] hover:underline cursor-pointer"
                                >
                                  {expandedSpresetScript === "toolFormatter"
                                    ? "收起 toolCallFormatter ▲"
                                    : "查看 toolCallFormatter ▾"}
                                </button>
                              )}
                              {sp.outputPreprocessing?.script?.trim() && (
                                <button
                                  type="button"
                                  onClick={() =>
                                    setExpandedSpresetScript((cur) =>
                                      cur === "outputScript" ? null : "outputScript",
                                    )
                                  }
                                  className="text-[#38487E] hover:underline cursor-pointer"
                                >
                                  {expandedSpresetScript === "outputScript"
                                    ? "收起输出清理脚本 ▲"
                                    : "查看输出清理脚本 ▾"}
                                </button>
                              )}
                            </div>
                            {expandedSpresetScript === "toolFormatter" && (
                              <pre className="max-h-56 overflow-auto rounded border border-[#E5D6B8] bg-[#FAF4E8] p-2.5 font-mono text-[12px] leading-relaxed text-[#3B2E20]">
                                {sp.outputPreprocessing?.toolCallFormatter?.script}
                              </pre>
                            )}
                            {expandedSpresetScript === "outputScript" && (
                              <pre className="max-h-56 overflow-auto rounded border border-[#E5D6B8] bg-[#FAF4E8] p-2.5 font-mono text-[12px] leading-relaxed text-[#3B2E20]">
                                {sp.outputPreprocessing?.script}
                              </pre>
                            )}
                          </div>

                          {/* 4. ChatSquash */}
                          <div className="rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] p-3.5 space-y-2">
                            <div className="flex items-center justify-between gap-2">
                              <div className="flex items-center gap-2">
                                <GrimoireCheckbox
                                  checked={Boolean(sp.chatSquash?.enabled)}
                                  onChange={(checked) =>
                                    updateSP({
                                      chatSquash: {
                                        ...sp.chatSquash,
                                        enabled: checked,
                                      },
                                    })
                                  }
                                  ariaLabel="启用 ChatSquash"
                                />
                                <span className="text-[13px] font-medium text-[#2F2317]">
                                  消息压平 (ChatSquash)
                                </span>
                              </div>
                              <span className="rounded bg-[#F3E9D6] px-2 py-0.5 font-mono text-[11.5px] text-[#7A6347]">
                                role={sp.chatSquash?.role || "user"}
                              </span>
                            </div>
                            <p className="text-[12px] leading-relaxed text-[#7A6448]">
                              将多轮历史对话按预设前缀/分隔符压平为单条消息；停用时保持原生消息数组，仅由请求终审脚本接管。
                            </p>
                            {sp.chatSquash?.stopString && (
                              <div className="font-mono text-[12px] text-[#7D684A]">
                                stopString: {JSON.stringify(sp.chatSquash.stopString)}
                              </div>
                            )}
                          </div>
                        </div>

                        {/* Isolated presetStorage (`localStorage` shim) */}
                        <div className="space-y-3 rounded-[10px] border border-[#DECBA8] bg-[#FBF6EA]/90 p-3.5">
                          <div className="grimoire-section-rule justify-between">
                            <div className="flex items-center gap-2">
                              <span>III</span>
                              <span>预设隔离配置存储（presetStorage / localStorage 垫片）</span>
                            </div>
                            <span className="text-[12px] font-normal text-[#826D4F]">
                              {presetStorageLoading
                                ? "载入中…"
                                : presetStorageDirty
                                  ? "有未保存修改"
                                  : `${Object.keys(presetStorageEntries).length} 项键`}
                            </span>
                          </div>

                          {hasCatGodConfig && (
                            <div className="rounded-[8px] border border-[#D8C19A] bg-[#FFFDF8] p-3.5 space-y-2.5">
                              <div className="flex items-center justify-between gap-2">
                                <span className="text-[13px] font-medium text-[#7A2A34]">
                                  ✦ 小猫之神预设快捷配置（CatGod_Oracle_State）
                                </span>
                                <span className="text-[12px] text-[#8A7557]">
                                  替代酒馆助手悬浮菜单，零 DOM 注入
                                </span>
                              </div>
                              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3 text-[12.5px]">
                                <div>
                                  <label className="mb-1 block text-[12.5px] font-medium text-[#6E5940]">
                                    运行模式
                                  </label>
                                  <Select
                                    tone={selectTone}
                                    size="sm"
                                    aria-label="运行模式"
                                    value={catGodState.mode ?? "theater"}
                                    onChange={(val) =>
                                      updateCatGodOracleState((prev) => ({
                                        ...prev,
                                        mode: val,
                                      }))
                                    }
                                    options={[
                                      { value: "theater", label: "剧场模式 (theater)" },
                                      { value: "chat", label: "轻聊模式 (chat)" },
                                    ]}
                                  />
                                </div>
                                <div className="flex items-center gap-2 pt-4">
                                  <GrimoireCheckbox
                                    checked={Boolean(catGodState.deepThink)}
                                    onChange={(checked) =>
                                      updateCatGodOracleState((prev) => ({
                                        ...prev,
                                        deepThink: checked,
                                      }))
                                    }
                                    ariaLabel="开启深度推演 deepThink"
                                  />
                                  <span className="text-[#3C2E20]">深度大思考 (deepThink)</span>
                                </div>
                                <div className="flex items-center gap-2 pt-4">
                                  <GrimoireCheckbox
                                    checked={catGodState.chat?.autoReturn !== false}
                                    onChange={(checked) =>
                                      updateCatGodOracleState((prev) => ({
                                        ...prev,
                                        chat: {
                                          ...(prev.chat && typeof prev.chat === "object"
                                            ? (prev.chat as Record<string, unknown>)
                                            : {}),
                                          autoReturn: checked,
                                        },
                                      }))
                                    }
                                    ariaLabel="轻聊自动回剧场"
                                  />
                                  <span className="text-[#3C2E20]">轻聊自动回剧场</span>
                                </div>
                              </div>
                            </div>
                          )}

                          <div className="space-y-1.5">
                            <label className="block text-[12.5px] font-medium text-[#6D5A42]">
                              原始键值 JSON（与本预设一一绑定，存储在{" "}
                              <code className="font-mono text-[12px]">
                                Data/Theater/preset_storage/
                              </code>
                              ）
                            </label>
                            <textarea
                              rows={6}
                              value={presetStorageRawJson}
                              onChange={(e) => {
                                setPresetStorageRawJson(e.target.value);
                                setPresetStorageRawError(null);
                                setPresetStorageDirty(true);
                              }}
                              className="grimoire-ledger-area w-full font-mono !text-[12px] leading-relaxed resize-y"
                            />
                            {presetStorageRawError && (
                              <div className="rounded border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1 text-[12px] text-[#9A3535]">
                                {presetStorageRawError}
                              </div>
                            )}
                            <div className="flex items-center justify-end gap-2 pt-1">
                              <GrimoireButton
                                variant="parchment"
                                size="sm"
                                disabled={busy || !presetDraft.id}
                                onClick={() => void handleClearPresetStorage()}
                              >
                                清空存储
                              </GrimoireButton>
                              <GrimoireButton
                                variant="seal"
                                size="sm"
                                disabled={busy || !presetDraft.id}
                                onClick={() => void handleSavePresetStorage()}
                              >
                                保存扩展存储
                              </GrimoireButton>
                            </div>
                          </div>
                        </div>
                      </>
                    );
                  })()
                )}
              </div>
            ) : (
              /* ── SUB-TAB 4: PRESET-LEVEL REGEX SCRIPTS ───────────────────── */
              <div className="space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#DECBA8] pb-2">
                  <div>
                    <span className="text-[13.5px] font-semibold tracking-[0.04em] text-[#3A2C1D]">
                      ※ 预设内置正则脚本
                    </span>
                    <span className="ml-2 text-[12px] text-[#8B7658]">
                      启用 {presetDraft.regexScripts.filter((r) => r.enabled).length}/
                      {presetDraft.regexScripts.length} 项 · 勾选或编辑后点底部「保存卷轴修改」生效
                    </span>
                  </div>
                  <input
                    type="search"
                    value={presetRegexSearch}
                    onChange={(e) => setPresetRegexSearch(e.target.value)}
                    placeholder="搜索正则名称或表达式…"
                    className={`${inputCls} !w-56 !py-1 text-[12.5px]`}
                  />
                </div>

                {presetDraft.regexScripts.length === 0 ? (
                  <div className="rounded-[10px] border border-dashed border-[#D8C7A8] bg-[#FBF6EA]/70 p-6 text-center text-[12.5px] text-[#7A6448]">
                    当前预设未绑定任何正则脚本。
                  </div>
                ) : (
                  (() => {
                    const q = presetRegexSearch.trim().toLowerCase();
                    const indexed = presetDraft.regexScripts.map((rx, origIdx) => ({
                      rx,
                      origIdx,
                      rowKey: rx.id ? `${rx.id}__${origIdx}` : `rx_idx_${origIdx}`,
                    }));
                    const filtered = q
                      ? indexed.filter(
                          ({ rx }) =>
                            (rx.name ?? "").toLowerCase().includes(q) ||
                            (rx.findRegex ?? "").toLowerCase().includes(q),
                        )
                      : indexed;
                    if (filtered.length === 0) {
                      return (
                        <div className="rounded-[10px] border border-dashed border-[#D8C7A8] p-4 text-center text-[12.5px] text-[#8B7659]">
                          未找到匹配「{presetRegexSearch.trim()}」的预设正则
                        </div>
                      );
                    }
                    return (
                      <div className="space-y-2">
                        {filtered.map(({ rx, origIdx, rowKey }) => {
                          const expanded = expandedPresetRegexId === rowKey;
                          const depthLabel =
                            rx.minDepth != null || rx.maxDepth != null
                              ? `深度 ${rx.minDepth ?? 0}..${rx.maxDepth ?? "∞"}`
                              : null;
                          return (
                            <div
                              key={rowKey}
                              className={`rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] transition-opacity ${
                                rx.enabled ? "" : "opacity-65"
                              }`}
                            >
                              <div className="flex items-center gap-2.5 px-3 py-2.5">
                                <GrimoireCheckbox
                                  checked={rx.enabled}
                                  onChange={(checked) =>
                                    updatePresetRegexScriptAt(origIdx, { enabled: checked })
                                  }
                                  ariaLabel={`启用或停用正则 ${rx.name || rx.id}`}
                                />
                                <button
                                  type="button"
                                  onClick={() =>
                                    setExpandedPresetRegexId(expanded ? null : rowKey)
                                  }
                                  className="min-w-0 flex-1 text-left cursor-pointer"
                                >
                                  <div className="flex flex-wrap items-center gap-1.5">
                                    <span className="truncate text-[13px] font-medium text-[#2C2116]">
                                      {rx.name || rx.id || `正则 #${origIdx + 1}`}
                                    </span>
                                    {rx.markdownOnly && (
                                      <span className="rounded bg-[#F3E9D6] px-2 py-0.5 text-[11.5px] text-[#7A6347]">
                                        仅展示
                                      </span>
                                    )}
                                    {rx.promptOnly && (
                                      <span className="rounded bg-[#EEF1FA] px-2 py-0.5 text-[11.5px] text-[#38487E]">
                                        仅提示词
                                      </span>
                                    )}
                                    {depthLabel && (
                                      <span className="rounded bg-[#F8E9E4] px-2 py-0.5 font-mono text-[11.5px] text-[#862D3A]">
                                        {depthLabel}
                                      </span>
                                    )}
                                    {(rx.placement ?? []).map((pl) => (
                                      <span
                                        key={pl}
                                        className="rounded border border-[#E4D5B8] px-1.5 py-0.5 font-mono text-[11.5px] text-[#8B7658]"
                                      >
                                        {pl}
                                      </span>
                                    ))}
                                  </div>
                                  <div className="mt-1 truncate font-mono text-[12px] text-[#8B7658]">
                                    {rx.findRegex}
                                  </div>
                                </button>
                                <button
                                  type="button"
                                  onClick={() =>
                                    setExpandedPresetRegexId(expanded ? null : rowKey)
                                  }
                                  className="shrink-0 text-[12px] text-[#6D5A42] hover:text-[#2C2116] cursor-pointer"
                                >
                                  {expanded ? "收起 ▴" : "详情 ▾"}
                                </button>
                              </div>

                              {expanded && (
                                <div className="space-y-2.5 border-t border-[#EAE0CA] bg-[#FAF5EA]/70 px-3.5 py-3">
                                  <div>
                                    <label className="mb-0.5 block text-[12.5px] font-medium text-[#6D5A42]">
                                      匹配正则（Find Regex）
                                    </label>
                                    <input
                                      className={`${inputCls} font-mono !text-[12.5px]`}
                                      value={rx.findRegex}
                                      onChange={(e) =>
                                        updatePresetRegexScriptAt(origIdx, {
                                          findRegex: e.target.value,
                                        })
                                      }
                                    />
                                  </div>
                                  <div>
                                    <label className="mb-0.5 block text-[12.5px] font-medium text-[#6D5A42]">
                                      替换文本（Replace String，留空即删除匹配项）
                                    </label>
                                    <textarea
                                      rows={4}
                                      className="grimoire-ledger-area w-full font-mono !text-[12.5px] leading-relaxed resize-y"
                                      value={rx.replaceString}
                                      onChange={(e) =>
                                        updatePresetRegexScriptAt(origIdx, {
                                          replaceString: e.target.value,
                                        })
                                      }
                                    />
                                  </div>
                                  <div className="flex flex-wrap items-center gap-4 text-[12.5px] text-[#4C3B28]">
                                    <label className="inline-flex items-center gap-1 cursor-pointer">
                                      <input
                                        type="checkbox"
                                        className={checkCls}
                                        checked={rx.markdownOnly}
                                        onChange={(e) =>
                                          updatePresetRegexScriptAt(origIdx, {
                                            markdownOnly: e.target.checked,
                                          })
                                        }
                                      />
                                      仅影响展示（markdownOnly）
                                    </label>
                                    <label className="inline-flex items-center gap-1 cursor-pointer">
                                      <input
                                        type="checkbox"
                                        className={checkCls}
                                        checked={rx.promptOnly}
                                        onChange={(e) =>
                                          updatePresetRegexScriptAt(origIdx, {
                                            promptOnly: e.target.checked,
                                          })
                                        }
                                      />
                                      仅影响提示词（promptOnly）
                                    </label>
                                    <div className="flex items-center gap-1.5">
                                      <span className="text-[12px] text-[#7A664C]">最小深度 (minDepth)</span>
                                      <input
                                        type="number"
                                        min="0"
                                        placeholder="无"
                                        className={`${inputCls} !w-16 !py-0.5 font-mono text-[12px]`}
                                        value={rx.minDepth ?? ""}
                                        onChange={(e) =>
                                          updatePresetRegexScriptAt(origIdx, {
                                            minDepth: parseOptionalInt(e.target.value),
                                          })
                                        }
                                      />
                                      <span className="text-[12px] text-[#7A664C]">最大深度 (maxDepth)</span>
                                      <input
                                        type="number"
                                        min="0"
                                        placeholder="无"
                                        className={`${inputCls} !w-16 !py-0.5 font-mono text-[12px]`}
                                        value={rx.maxDepth ?? ""}
                                        onChange={(e) =>
                                          updatePresetRegexScriptAt(origIdx, {
                                            maxDepth: parseOptionalInt(e.target.value),
                                          })
                                        }
                                      />
                                    </div>
                                  </div>
                                </div>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    );
                  })()
                )}
              </div>
            )}
          </div>

          {/* Sticky preset action bar */}
          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#DECBA8] bg-[#F4E9D6]/85 px-4 py-2.5">
            <div className="flex flex-wrap items-center gap-2">
              <GrimoireButton
                variant="parchment"
                size="sm"
                onClick={() => void handleSetGlobalPreset(presetDraft.id)}
                disabled={busy || !presetDraft.id || presetDraft.id === activePresetId}
              >
                设为全局默认
              </GrimoireButton>
              {activeCard &&
                presetDraft.id &&
                (() => {
                  const isBoundToCurrentCard = cardPresetPrefs[activeCard.id] === presetDraft.id;
                  return (
                    <GrimoireButton
                      variant={isBoundToCurrentCard ? "seal" : "parchment"}
                      size="sm"
                      onClick={() =>
                        void handleSetCardBoundPreset(
                          activeCard.id,
                          isBoundToCurrentCard ? null : presetDraft.id,
                          activeCard.name,
                        )
                      }
                      disabled={busy}
                      title={
                        isBoundToCurrentCard
                          ? `取消「${activeCard.name}」的专属预设绑定`
                          : `将此预设绑定给「${activeCard.name}」（以后新开篇章自动应用）`
                      }
                    >
                      {isBoundToCurrentCard ? "🔗 取消绑卡" : "🔗 绑至当前卡"}
                    </GrimoireButton>
                  );
                })()}
              {activeSession && (
                <GrimoireButton
                  variant="parchment"
                  size="sm"
                  onClick={() => void handleBindSessionPreset(presetDraft.id)}
                  disabled={busy || !presetDraft.id || activeSession.presetId === presetDraft.id}
                >
                  应用于当前篇章
                </GrimoireButton>
              )}
              {activeSession?.presetId && (
                <GrimoireButton
                  variant="parchment"
                  size="sm"
                  onClick={() => void handleUnpinSessionPreset()}
                  disabled={busy}
                  title="取消当前篇章的预设锁定，改为自动跟随全局默认预设"
                >
                  跟随全局默认
                </GrimoireButton>
              )}
              <GrimoireButton
                variant="parchment"
                size="sm"
                onClick={() => void handleExportPresetJson(presetDraft.id, presetDraft.name)}
                disabled={busy || !presetDraft.id}
                title="导出为 SillyTavern OpenAI/CC 兼容预设 JSON 文件"
              >
                导出预设 JSON
              </GrimoireButton>
              {!presetDraft.builtin && (
                <GrimoireButton
                  variant="danger"
                  size="sm"
                  onClick={() => handleDeletePreset(presetDraft.id)}
                  disabled={busy}
                >
                  删除预设
                </GrimoireButton>
              )}
            </div>
            <div className="flex items-center gap-2">
              {presetDirty && savedSelectedPreset && (
                <>
                  <span className="rounded-full border border-[#C67B5C]/55 bg-[#FBF0EA] px-2 py-0.5 text-[12px] font-medium text-[#8C3726]">
                    未保存
                  </span>
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    disabled={busy}
                    onClick={() => {
                      const savedJson = JSON.stringify(savedSelectedPreset);
                      lastLoadedPresetRef.current = {
                        id: savedSelectedPreset.id,
                        json: savedJson,
                      };
                      setPresetDraft(JSON.parse(savedJson));
                      showFlash("已放弃未保存修改");
                    }}
                  >
                    放弃修改
                  </GrimoireButton>
                </>
              )}
              <GrimoireButton
                variant="seal"
                size="md"
                onClick={handleSavePreset}
                disabled={busy || isSelectedPresetHydrating}
              >
                {isSelectedPresetHydrating
                  ? "正在加载预设详情…"
                  : presetDirty
                    ? "保存卷轴修改 *"
                    : "保存卷轴修改"}
              </GrimoireButton>
            </div>
          </div>
        </div>
      ) : (
        <div className={`${cardBg} flex items-center justify-center p-6 text-[13px] text-[#7D6A50]`}>
          请选择或导入一份叙事预设
        </div>
      )}
    </div>
  );
}
