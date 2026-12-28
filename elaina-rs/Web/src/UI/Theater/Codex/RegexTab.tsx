import { useEffect, useMemo, useRef, useState } from "react";
import {
  theaterApi,
  type TheaterCharacterCard,
  type TheaterPreset,
  type TheaterRegexPlacement,
  type TheaterRegexScript,
  type TheaterSession,
  type TheaterWorldbook,
} from "../../../Service/theaterApi";
import { Select } from "../../ui/select";
import { confirmTheaterAction } from "../theaterConfirmStore";
import { assetBadgeToneClass, classifyGlobalRegexScript } from "../theaterAssetBadges";
import {
  detectPromptOnlyShellStripRisk,
  makeClientId,
  parseOptionalInt,
} from "./codexHelpers";
import type { CodexHydrationBridge, CodexSharedTabProps } from "./codexTypes";

export interface RegexTabProps extends CodexSharedTabProps {
  presets: TheaterPreset[];
  worldbooks: TheaterWorldbook[];
  globalRegexScripts: TheaterRegexScript[];
  selectedPresetId: string;
  activePresetId: string;
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  hydration: CodexHydrationBridge;
  scopeRequest?: { scope: "global" | "card" | "preset"; nonce: number } | null;
}

export default function RegexTab({
  ui,
  isDarkCodex,
  busy,
  setBusy,
  showFlash,
  reloadAll,
  onReportDirty,
  presets,
  worldbooks,
  globalRegexScripts,
  selectedPresetId,
  activePresetId,
  activeSession,
  activeCard,
  hydration,
  scopeRequest = null,
}: RegexTabProps) {
  const { cardBg, inputCls, selectTone, btnPrimary, checkCls } = ui;
  const [regexScope, setRegexScope] = useState<"global" | "card" | "preset">(
    scopeRequest?.scope ?? "global",
  );
  const [regexPresetId, setRegexPresetId] = useState<string>("");
  const [regexSearch, setRegexSearch] = useState<string>("");
  const [editingRegex, setEditingRegex] = useState<TheaterRegexScript | null>(null);
  const [editingBaselineJson, setEditingBaselineJson] = useState<string>("");
  const lastScopeNonceRef = useRef<number>(scopeRequest?.nonce ?? 0);
  const regexDirtyRef = useRef<boolean>(false);

  useEffect(() => {
    if (scopeRequest && scopeRequest.nonce !== lastScopeNonceRef.current) {
      lastScopeNonceRef.current = scopeRequest.nonce;
      setRegexScope(scopeRequest.scope);
      setEditingRegex(null);
      setEditingBaselineJson("");
    }
  }, [scopeRequest]);

  const effectiveRegexPreset = useMemo(() => {
    if (presets.length === 0) return null;
    const preferredId =
      regexPresetId ||
      selectedPresetId ||
      activeSession?.presetId ||
      activePresetId ||
      presets[0].id;
    return presets.find((p) => p.id === preferredId) ?? presets[0];
  }, [presets, regexPresetId, selectedPresetId, activeSession?.presetId, activePresetId]);

  // Auto-hydrate selected preset when browsing or editing preset-scoped regex scripts
  useEffect(() => {
    if (regexScope === "preset" && effectiveRegexPreset?.slim) {
      hydration.hydrateSlimPreset(effectiveRegexPreset.id);
    }
  }, [regexScope, effectiveRegexPreset?.id, effectiveRegexPreset?.slim]);

  const currentRegexList =
    regexScope === "card" && activeCard
      ? (activeCard.regexScripts ?? [])
      : regexScope === "preset" && effectiveRegexPreset
        ? (effectiveRegexPreset.regexScripts ?? [])
        : globalRegexScripts;

  const filteredRegexList = useMemo(() => {
    const q = regexSearch.trim().toLowerCase();
    if (!q) return currentRegexList;
    return currentRegexList.filter(
      (rx) =>
        (rx.name || "").toLowerCase().includes(q) ||
        (rx.findRegex || "").toLowerCase().includes(q) ||
        rx.id.toLowerCase().includes(q),
    );
  }, [currentRegexList, regexSearch]);

  const regexDirty = useMemo(() => {
    if (!editingRegex) return false;
    return JSON.stringify(editingRegex) !== editingBaselineJson;
  }, [editingRegex, editingBaselineJson]);
  regexDirtyRef.current = regexDirty;

  useEffect(() => {
    onReportDirty?.({ dirty: regexDirty, label: "正则脚本" });
  }, [regexDirty, onReportDirty]);

  useEffect(() => {
    return () => {
      onReportDirty?.({ dirty: false, label: "正则脚本" });
    };
  }, [onReportDirty]);

  const runWithDiscardGuard = (actionDesc: string, action: () => void) => {
    if (!regexDirtyRef.current) {
      action();
      return;
    }
    void confirmTheaterAction({
      title: "放弃正则修改？",
      message: `当前正则脚本存在未保存的修改，${actionDesc}将放弃这些修改。确定继续？`,
      confirmLabel: "确定放弃",
      cancelLabel: "继续编辑",
    }).then((ok) => {
      if (ok) action();
    });
  };

  const handleSwitchScope = (nextScope: "global" | "card" | "preset") => {
    if (nextScope === regexScope) return;
    runWithDiscardGuard("切换作用域", () => {
      setRegexScope(nextScope);
      setEditingRegex(null);
      setEditingBaselineJson("");
    });
  };

  const handleSelectRegexPreset = (nextPresetId: string) => {
    if (nextPresetId === effectiveRegexPreset?.id) return;
    runWithDiscardGuard("切换目标预设", () => {
      setRegexPresetId(nextPresetId);
      setEditingRegex(null);
      setEditingBaselineJson("");
    });
  };

  const handleSelectRegexScript = (rx: TheaterRegexScript) => {
    if (editingRegex?.id && editingRegex.id === rx.id) return;
    runWithDiscardGuard("切换正则脚本", () => {
      const snap = JSON.stringify(rx);
      setEditingRegex(JSON.parse(snap));
      setEditingBaselineJson(snap);
    });
  };

  const handleCreateNewRegex = () => {
    runWithDiscardGuard("新建正则脚本", () => {
      const fresh: TheaterRegexScript = {
        id: "",
        name: "新正则脚本",
        enabled: true,
        findRegex: "",
        replaceString: "",
        placement: ["ai_output"],
        markdownOnly: false,
        promptOnly: false,
        runOnEdit: false,
      };
      setEditingRegex(fresh);
      setEditingBaselineJson(JSON.stringify(fresh));
    });
  };

  const editingShellRisk = useMemo(
    () => (editingRegex ? detectPromptOnlyShellStripRisk(editingRegex) : null),
    [editingRegex],
  );

  const persistRegexScript = async (
    target: TheaterRegexScript,
    options?: { keepEditing?: boolean; flashMessage?: string },
  ) => {
    setBusy(true);
    try {
      let persisted: TheaterRegexScript;
      if (regexScope === "card" && activeCard) {
        const baseCard = activeCard.isSummary
          ? await theaterApi.getCard(activeCard.id)
          : activeCard;
        const list = [...(baseCard.regexScripts ?? [])];
        const idx = list.findIndex((r) => r.id === target.id);
        const withId = target.id ? target : { ...target, id: makeClientId("rx") };
        if (idx >= 0) list[idx] = withId;
        else list.push(withId);
        await theaterApi.updateCardRegex(activeCard.id, list);
        persisted = withId;
      } else if (regexScope === "preset" && effectiveRegexPreset) {
        const fullPreset = effectiveRegexPreset.slim
          ? await theaterApi.getPreset(effectiveRegexPreset.id)
          : effectiveRegexPreset;
        const list = [...(fullPreset.regexScripts ?? [])];
        const idx = list.findIndex((r) => r.id === target.id);
        const withId = target.id ? target : { ...target, id: makeClientId("rx") };
        if (idx >= 0) list[idx] = withId;
        else list.push(withId);
        const saved = await theaterApi.savePreset({
          ...fullPreset,
          slim: false,
          regexScripts: list,
        });
        hydration.mergeHydratedPresetIntoSnapshot({
          ...saved,
          slim: false,
          promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
          regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
          helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
        });
        persisted = withId;
      } else {
        persisted = await theaterApi.saveRegexScript(target);
      }
      await reloadAll();
      if (options?.keepEditing) {
        const snap = JSON.stringify(persisted);
        setEditingRegex(JSON.parse(snap));
        setEditingBaselineJson(snap);
      } else {
        setEditingRegex(null);
        setEditingBaselineJson("");
      }
      showFlash(options?.flashMessage ?? `已保存正则脚本「${persisted.name || "未命名"}」`);
    } catch (err) {
      showFlash(`保存正则失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSaveRegex = async () => {
    if (!editingRegex) return;
    await persistRegexScript(editingRegex);
  };

  const handleQuickDisableShellRisk = async () => {
    if (!editingRegex) return;
    const patched: TheaterRegexScript = { ...editingRegex, enabled: false };
    await persistRegexScript(patched, {
      keepEditing: true,
      flashMessage: `已关闭正则脚本「${patched.name || "未命名"}」`,
    });
  };

  const handleQuickRaiseMinDepth = async () => {
    if (!editingRegex) return;
    const patched: TheaterRegexScript = { ...editingRegex, minDepth: 8 };
    await persistRegexScript(patched, {
      keepEditing: true,
      flashMessage: `已将「${patched.name || "未命名"}」最小深度调整为 8`,
    });
  };

  const applyBatchEnabledForIds = async (
    targetIds: Set<string>,
    enable: boolean,
    flashMessage: string,
  ) => {
    if (targetIds.size === 0) return;
    setBusy(true);
    try {
      if (regexScope === "card" && activeCard) {
        const baseCard = activeCard.isSummary
          ? await theaterApi.getCard(activeCard.id)
          : activeCard;
        const nextList = (baseCard.regexScripts ?? []).map((r) =>
          targetIds.has(r.id) ? { ...r, enabled: enable } : r,
        );
        await theaterApi.updateCardRegex(activeCard.id, nextList);
      } else if (regexScope === "preset" && effectiveRegexPreset) {
        const fullPreset = effectiveRegexPreset.slim
          ? await theaterApi.getPreset(effectiveRegexPreset.id)
          : effectiveRegexPreset;
        const nextList = (fullPreset.regexScripts ?? []).map((r) =>
          targetIds.has(r.id) ? { ...r, enabled: enable } : r,
        );
        const saved = await theaterApi.savePreset({
          ...fullPreset,
          slim: false,
          regexScripts: nextList,
        });
        hydration.mergeHydratedPresetIntoSnapshot({
          ...saved,
          slim: false,
          promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
          regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
          helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
        });
      } else {
        const targets = globalRegexScripts.filter(
          (r) => targetIds.has(r.id) && r.enabled !== enable,
        );
        for (const rx of targets) {
          await theaterApi.saveRegexScript({ ...rx, enabled: enable });
        }
      }
      await reloadAll();
      if (editingRegex?.id && targetIds.has(editingRegex.id)) {
        setEditingRegex((prev) => (prev ? { ...prev, enabled: enable } : prev));
        setEditingBaselineJson((prev) => {
          if (!prev) return prev;
          try {
            const parsed = JSON.parse(prev) as TheaterRegexScript;
            return JSON.stringify({ ...parsed, enabled: enable });
          } catch {
            return prev;
          }
        });
      }
      showFlash(flashMessage);
    } catch (err) {
      showFlash(`更新正则启用状态失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleQuickToggleRegex = async (rx: TheaterRegexScript, enabled: boolean) => {
    await applyBatchEnabledForIds(
      new Set([rx.id]),
      enabled,
      `${enabled ? "已启用" : "已停用"}正则脚本「${rx.name || rx.id}」`,
    );
  };

  const handleBatchToggleFilteredRegex = async (enable: boolean) => {
    const toChange = filteredRegexList.filter((rx) => rx.enabled !== enable);
    if (toChange.length === 0) return;
    await applyBatchEnabledForIds(
      new Set(toChange.map((rx) => rx.id)),
      enable,
      enable
        ? `已开启当前筛选范围内 ${toChange.length} 条正则脚本`
        : `已停用当前筛选范围内 ${toChange.length} 条正则脚本`,
    );
  };

  const handleDeleteRegex = async (scriptId: string) => {
    setBusy(true);
    try {
      if (regexScope === "card" && activeCard) {
        const baseCard = activeCard.isSummary
          ? await theaterApi.getCard(activeCard.id)
          : activeCard;
        const next = (baseCard.regexScripts ?? []).filter((r) => r.id !== scriptId);
        await theaterApi.updateCardRegex(activeCard.id, next);
      } else if (regexScope === "preset" && effectiveRegexPreset) {
        const fullPreset = effectiveRegexPreset.slim
          ? await theaterApi.getPreset(effectiveRegexPreset.id)
          : effectiveRegexPreset;
        const next = (fullPreset.regexScripts ?? []).filter((r) => r.id !== scriptId);
        const saved = await theaterApi.savePreset({
          ...fullPreset,
          slim: false,
          regexScripts: next,
        });
        hydration.mergeHydratedPresetIntoSnapshot({
          ...saved,
          slim: false,
          promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
          regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
          helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
        });
      } else {
        await theaterApi.deleteRegexScript(scriptId);
      }
      await reloadAll();
      if (editingRegex?.id === scriptId) {
        setEditingRegex(null);
        setEditingBaselineJson("");
      }
      showFlash("已删除正则脚本");
    } catch (err) {
      showFlash(`删除正则失败：${String(err)}`);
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

  return (
    <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
      <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
        <div className="mb-2 flex rounded-[7px] border border-[#DFCEAE] bg-[#F5ECDB] p-0.5 text-[12.5px]">
          <button
            type="button"
            onClick={() => handleSwitchScope("global")}
            className={`flex-1 rounded-[5px] py-1 cursor-pointer ${
              regexScope === "global"
                ? "bg-[#FFFDF8] font-medium text-[#7F2A2A]"
                : "text-[#6D5A42]"
            }`}
          >
            全局 ({globalRegexScripts.length})
          </button>
          {presets.length > 0 && (
            <button
              type="button"
              onClick={() => handleSwitchScope("preset")}
              className={`flex-1 rounded-[5px] py-1 cursor-pointer ${
                regexScope === "preset"
                  ? "bg-[#FFFDF8] font-medium text-[#7F2A2A]"
                  : "text-[#6D5A42]"
              }`}
            >
              预设正则 (
              {effectiveRegexPreset
                ? effectiveRegexPreset.slim
                  ? (effectiveRegexPreset.regexCount ?? effectiveRegexPreset.regexScripts.length)
                  : effectiveRegexPreset.regexScripts.length
                : 0}
              )
            </button>
          )}
          {activeCard && (
            <button
              type="button"
              onClick={() => handleSwitchScope("card")}
              className={`flex-1 rounded-[5px] py-1 cursor-pointer ${
                regexScope === "card"
                  ? "bg-[#FFFDF8] font-medium text-[#7F2A2A]"
                  : "text-[#6D5A42]"
              }`}
            >
              卡片 (
              {activeCard.isSummary
                ? (activeCard.regexCount ?? activeCard.regexScripts?.length ?? 0)
                : (activeCard.regexScripts?.length ?? 0)}
              )
            </button>
          )}
        </div>

        {regexScope === "preset" && presets.length > 0 && (
          <Select
            tone={selectTone}
            size="xs"
            value={effectiveRegexPreset?.id ?? ""}
            onChange={handleSelectRegexPreset}
            aria-label="选择要查看正则的叙事预设"
            className="mb-2"
            options={presets.map((p) => ({
              value: p.id,
              label: `${p.name} (${p.regexCount ?? p.regexScripts.length})`,
            }))}
          />
        )}

        <button
          type="button"
          onClick={handleCreateNewRegex}
          className={`${btnPrimary} mb-2 w-full`}
        >
          + 新增正则脚本
        </button>

        {/* Compact Search & Batch Toggle Bar */}
        <div className="mb-2 space-y-1.5">
          <div className="relative">
            <input
              type="text"
              className={`${inputCls} !py-1 !text-[12px] ${regexSearch ? "!pr-6" : ""}`}
              placeholder="筛选脚本名 / 正则表达式…"
              value={regexSearch}
              onChange={(e) => setRegexSearch(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape" && regexSearch) {
                  e.preventDefault();
                  e.stopPropagation();
                  setRegexSearch("");
                }
              }}
            />
            {regexSearch && (
              <button
                type="button"
                aria-label="清空正则筛选"
                onClick={() => setRegexSearch("")}
                className="absolute right-1.5 top-1/2 -translate-y-1/2 rounded px-1 text-[11px] text-[#8B7658] hover:text-[#2C2116] cursor-pointer"
              >
                ✕
              </button>
            )}
          </div>
          {filteredRegexList.length > 0 && (
            <div className="flex items-center justify-between gap-1.5 px-0.5 text-[11.5px]">
              <span className="font-mono text-[#7D684A]">
                启用 {filteredRegexList.filter((r) => r.enabled).length}/{filteredRegexList.length}
              </span>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  disabled={busy || filteredRegexList.every((r) => r.enabled)}
                  onClick={() => void handleBatchToggleFilteredRegex(true)}
                  className="text-[#38487E] hover:underline disabled:opacity-40 disabled:no-underline cursor-pointer disabled:cursor-not-allowed"
                >
                  本页全开
                </button>
                <span className="text-[#C5A265]/60">·</span>
                <button
                  type="button"
                  disabled={busy || filteredRegexList.every((r) => !r.enabled)}
                  onClick={() => void handleBatchToggleFilteredRegex(false)}
                  className="text-[#8A4A36] hover:underline disabled:opacity-40 disabled:no-underline cursor-pointer disabled:cursor-not-allowed"
                >
                  本页全关
                </button>
              </div>
            </div>
          )}
        </div>

        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-0.5">
          {filteredRegexList.map((rx) => {
            const attr =
              regexScope === "global" ? classifyGlobalRegexScript(rx, worldbooks) : null;
            const shellRisk = detectPromptOnlyShellStripRisk(rx);
            const isSelected = editingRegex?.id === rx.id;
            return (
              <div
                key={rx.id}
                role="button"
                tabIndex={0}
                onClick={() => handleSelectRegexScript(rx)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    handleSelectRegexScript(rx);
                  }
                }}
                className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors cursor-pointer ${
                  isSelected
                    ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                    : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                } ${!rx.enabled ? "opacity-65" : ""}`}
              >
                <div className="flex items-center justify-between gap-1.5">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <input
                      type="checkbox"
                      className={`${checkCls} shrink-0`}
                      checked={rx.enabled}
                      disabled={busy}
                      aria-label={`启用或停用正则脚本 ${rx.name || rx.id}`}
                      onClick={(e) => e.stopPropagation()}
                      onChange={(e) => void handleQuickToggleRegex(rx, e.target.checked)}
                    />
                    <span className="truncate text-[13px] font-medium text-[#2C2116]">
                      {rx.name || rx.id}
                    </span>
                  </div>
                  <span
                    className={`shrink-0 text-[11.5px] ${
                      rx.enabled ? "text-[#2E6B4E] font-medium" : "text-[#8A7557]"
                    }`}
                  >
                    {rx.enabled ? "启用" : "停用"}
                  </span>
                </div>
                {(attr || shellRisk) && (
                  <div className="mt-1.5 flex flex-wrap items-center gap-1">
                    {attr && (
                      <>
                        <span
                          className={`rounded-full border px-2 py-0.5 text-[11.5px] ${assetBadgeToneClass(
                            attr.tone,
                          )}`}
                        >
                          {attr.label}
                        </span>
                        <span className="rounded-full border border-[#DFCFAF] bg-[#FBF6EA] px-2 py-0.5 text-[11.5px] text-[#7A6347]">
                          {attr.directionLabel}
                        </span>
                      </>
                    )}
                    {shellRisk && (
                      <span
                        title={shellRisk.reason}
                        className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-medium ${
                          isDarkCodex
                            ? "border-[#d4a843]/45 bg-[#d4a843]/15 text-[#f3d17a]"
                            : "border-[#C58C38]/50 bg-[#FBF1DC] text-[#7A4D18]"
                        }`}
                      >
                        <span aria-hidden="true">⚠</span>
                        <span>可能诱导漏标签</span>
                      </span>
                    )}
                  </div>
                )}
                <div className="mt-1 truncate font-mono text-[12px] text-[#8B7658]">
                  {rx.findRegex}
                </div>
              </div>
            );
          })}
          {currentRegexList.length === 0 && (
            <div className="rounded-[8px] border border-dashed border-[#D8C7A8] p-3 text-center text-[12px] text-[#8B7659]">
              暂无正则脚本（导入含 extensions.regex_scripts 的酒馆卡会自动解析至此）。
            </div>
          )}
          {currentRegexList.length > 0 && filteredRegexList.length === 0 && (
            <div className="rounded-[8px] border border-dashed border-[#D8C7A8] p-3 text-center text-[12px] text-[#8B7659]">
              未匹配到符合「{regexSearch}」的正则脚本。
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
              <label className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] text-[#4C3B28]">
                <input
                  type="checkbox"
                  className={checkCls}
                  checked={editingRegex.enabled}
                  onChange={(e) => setEditingRegex({ ...editingRegex, enabled: e.target.checked })}
                />
                启用该脚本
              </label>
            </div>

            {editingShellRisk && (
              <div
                role="alert"
                className={`rounded-[8px] border px-3 py-2.5 text-[12.5px] leading-relaxed ${
                  isDarkCodex
                    ? "border-[#d4a843]/40 bg-[#d4a843]/10 text-[#f3e3bd]"
                    : "border-[#d4a843]/60 bg-[#FBF4E2] text-[#6B4316]"
                }`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span
                    className={`inline-flex items-center gap-1.5 font-medium ${
                      isDarkCodex ? "text-[#f3d17a]" : "text-[#7A4D18]"
                    }`}
                  >
                    <span aria-hidden="true">⚠</span>
                    <span>可能诱导漏标签（当前最小深度：{editingRegex.minDepth ?? "不限"}）</span>
                  </span>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleQuickDisableShellRisk()}
                      className={`cursor-pointer rounded-[6px] border px-2.5 py-1 text-[11.5px] font-medium transition-colors disabled:opacity-50 ${
                        isDarkCodex
                          ? "border-[#d4a843]/45 bg-[#d4a843]/15 text-[#f6d98c] hover:bg-[#d4a843]/25"
                          : "border-[#C58C38]/55 bg-[#FFFDF8] text-[#7A4D18] hover:bg-[#F6E6C4]"
                      }`}
                    >
                      关闭此规则
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleQuickRaiseMinDepth()}
                      className={`cursor-pointer rounded-[6px] border px-2.5 py-1 text-[11.5px] font-medium transition-colors disabled:opacity-50 ${
                        isDarkCodex
                          ? "border-[#d4a843]/45 bg-[#d4a843]/15 text-[#f6d98c] hover:bg-[#d4a843]/25"
                          : "border-[#C58C38]/55 bg-[#FFFDF8] text-[#7A4D18] hover:bg-[#F6E6C4]"
                      }`}
                    >
                      调大最小深度 (8)
                    </button>
                  </div>
                </div>
                <p className="mt-1.5 text-[12px] opacity-95">
                  此规则仅删除起止标签外壳（如 {editingShellRisk.tags.slice(0, 6).join(" / ")}）而保留内部正文，历史对话超过 minDepth 后模型可能模仿无标签写法，导致私聊/任务等卡片无法渲染。
                </p>
              </div>
            )}

            <div>
              <label className="text-[12.5px] font-medium text-[#7A664C]">
                匹配正则 Find Regex（支持 JS 风格 /pattern/gis 或普通正则）
              </label>
              <input
                className={`${inputCls} font-mono`}
                placeholder="/<thinking>[\s\S]*?<\/thinking>/gis"
                value={editingRegex.findRegex}
                onChange={(e) => setEditingRegex({ ...editingRegex, findRegex: e.target.value })}
              />
            </div>

            <div className="flex min-h-0 flex-1 flex-col">
              <label className="mb-1 text-[12.5px] font-medium text-[#7A664C]">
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

            <div className="flex flex-wrap items-center gap-4 text-[12.5px] text-[#4C3B28]">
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
                  checked={editingRegex.placement.includes("slash_command")}
                  onChange={() => toggleRegexPlacement("slash_command")}
                />
                斜杠命令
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
              <label className="inline-flex cursor-pointer items-center gap-1">
                <input
                  type="checkbox"
                  className={checkCls}
                  checked={editingRegex.placement.includes("world_info")}
                  onChange={() => toggleRegexPlacement("world_info")}
                />
                世界书
              </label>
              <label className="inline-flex cursor-pointer items-center gap-1">
                <input
                  type="checkbox"
                  className={checkCls}
                  checked={editingRegex.placement.includes("reasoning")}
                  onChange={() => toggleRegexPlacement("reasoning")}
                />
                思维链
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
              <label className="inline-flex items-center gap-1.5">
                <span className="text-[#7A664C]">最小深度 (minDepth)</span>
                <input
                  type="number"
                  min={0}
                  step={1}
                  placeholder="不限"
                  className={`${inputCls} !w-20 !px-2 !py-0.5 text-[12px]`}
                  value={editingRegex.minDepth ?? ""}
                  onChange={(e) =>
                    setEditingRegex({
                      ...editingRegex,
                      minDepth: parseOptionalInt(e.target.value),
                    })
                  }
                />
              </label>
              <label className="inline-flex items-center gap-1.5">
                <span className="text-[#7A664C]">最大深度 (maxDepth)</span>
                <input
                  type="number"
                  min={0}
                  step={1}
                  placeholder="不限"
                  className={`${inputCls} !w-20 !px-2 !py-0.5 text-[12px]`}
                  value={editingRegex.maxDepth ?? ""}
                  onChange={(e) =>
                    setEditingRegex({
                      ...editingRegex,
                      maxDepth: parseOptionalInt(e.target.value),
                    })
                  }
                />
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
              <div className="flex items-center gap-2">
                {regexDirty && (
                  <span className="rounded-full border border-[#C67B5C]/55 bg-[#FBF0EA] px-2 py-0.5 text-[12px] font-medium text-[#8C3726]">
                    未保存
                  </span>
                )}
                <button
                  type="button"
                  onClick={() => void handleSaveRegex()}
                  disabled={busy || !editingRegex.findRegex.trim()}
                  className={btnPrimary}
                >
                  {regexDirty ? "保存正则脚本 *" : "保存正则脚本"}
                </button>
              </div>
            </div>
          </div>
        ) : (
          <div className="flex h-full items-center justify-center text-[13px] text-[#7D6A50]">
            选择左侧正则脚本查看/编辑，或点击「+ 新增正则脚本」
          </div>
        )}
      </div>
    </div>
  );
}
