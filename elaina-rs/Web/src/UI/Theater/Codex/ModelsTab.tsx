import { useEffect, useMemo, useRef, useState } from "react";
import { commandBus, type ModelCatalogSnapshot } from "../../../Service/commandBus";
import { filterEnabledProviderModels } from "../../../Service/settings/modelCatalogState";
import {
  findMatchingModelProfile,
  theaterApi,
  type TheaterModelProfile,
  type TheaterPrefillMode,
  type TheaterRoleMergeStrategy,
} from "../../../Service/theaterApi";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { Select } from "../../ui/select";
import { confirmTheaterAction } from "../theaterConfirmStore";
import {
  formatShortModelName,
  MODEL_VENDOR_OPTIONS,
  TheaterVendorLogo,
} from "../TheaterVendorLogo";
import {
  createEmptyModelProfile,
  parseOptionalInt,
  parseOptionalNum,
} from "./codexHelpers";
import type { CodexSharedTabProps } from "./codexTypes";

export interface ModelsTabProps extends CodexSharedTabProps {
  modelProfiles: TheaterModelProfile[];
  initialModelTarget?: { provider: string; model: string } | null;
}

export default function ModelsTab({
  ui,
  busy,
  setBusy,
  showFlash,
  reloadAll,
  onReportDirty,
  modelProfiles,
  initialModelTarget = null,
}: ModelsTabProps) {
  const { cardBg, inputCls, selectTone } = ui;
  const [selectedModelProfileId, setSelectedModelProfileId] = useState<string>("");
  const [modelProfileDraft, setModelProfileDraft] = useState<TheaterModelProfile | null>(null);
  const [newProfileBaselineJson, setNewProfileBaselineJson] = useState<string>("");
  const lastLoadedProfileRef = useRef<{ id: string; json: string } | null>(null);
  const lastAppliedInitialTargetKeyRef = useRef<string | null>(null);
  const modelDirtyRef = useRef(false);
  const [modelSubTab, setModelSubTab] = useState<"core" | "overrides">("core");
  const [codexRuntimeConfig, setCodexRuntimeConfig] = useState<
    Awaited<ReturnType<typeof commandBus.getRuntimeConfig>> | null
  >(null);
  const [codexModelCatalog, setCodexModelCatalog] = useState<ModelCatalogSnapshot | null>(null);

  useEffect(() => {
    let active = true;
    Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (!active) return;
      if (cfg) setCodexRuntimeConfig(cfg);
      if (cat) setCodexModelCatalog(cat);
    });
    return () => {
      active = false;
    };
  }, []);

  const configuredModelEntries = useMemo(() => {
    const out: Array<{ provider: string; model: string }> = [];
    const seen = new Set<string>();
    const push = (provider: string, model: string) => {
      const p = provider.trim();
      const m = model.trim();
      if (!m) return;
      const key = `${p.toLowerCase()}::${m.toLowerCase()}`;
      if (seen.has(key)) return;
      seen.add(key);
      out.push({ provider: p, model: m });
    };
    if (initialModelTarget?.model) {
      push(initialModelTarget.provider, initialModelTarget.model);
    }
    if (codexRuntimeConfig?.narrative_primary?.model) {
      push(
        codexRuntimeConfig.narrative_primary.provider ?? "",
        codexRuntimeConfig.narrative_primary.model,
      );
    }
    if (codexRuntimeConfig?.memory_primary?.model) {
      push(
        codexRuntimeConfig.memory_primary.provider ?? "",
        codexRuntimeConfig.memory_primary.model,
      );
    }
    if (codexRuntimeConfig?.reason_primary?.model) {
      push(
        codexRuntimeConfig.reason_primary.provider ?? "",
        codexRuntimeConfig.reason_primary.model,
      );
    }
    if (codexRuntimeConfig?.reason_backup?.model) {
      push(codexRuntimeConfig.reason_backup.provider ?? "", codexRuntimeConfig.reason_backup.model);
    }
    for (const [prov, entry] of Object.entries(codexModelCatalog?.providers ?? {})) {
      const provCfg = codexRuntimeConfig?.providers?.[prov];
      const filtered = filterEnabledProviderModels(entry.models ?? [], provCfg);
      for (const m of filtered) {
        if (m.id?.trim()) push(prov, m.id.trim());
      }
      for (const id of provCfg?.enabled_models ?? []) {
        if (id?.trim()) push(prov, id.trim());
      }
    }
    for (const [prov, provCfg] of Object.entries(codexRuntimeConfig?.providers ?? {})) {
      for (const id of provCfg.enabled_models ?? []) {
        if (id?.trim()) push(prov, id.trim());
      }
    }
    return out;
  }, [initialModelTarget, codexRuntimeConfig, codexModelCatalog]);

  const savedSelectedProfile = useMemo(
    () =>
      selectedModelProfileId && selectedModelProfileId !== "__new__"
        ? (modelProfiles.find((p) => p.id === selectedModelProfileId) ?? null)
        : null,
    [modelProfiles, selectedModelProfileId],
  );

  const modelDirty = useMemo(() => {
    if (!modelProfileDraft) return false;
    if (selectedModelProfileId === "__new__") {
      return newProfileBaselineJson
        ? JSON.stringify(modelProfileDraft) !== newProfileBaselineJson
        : true;
    }
    if (!savedSelectedProfile) return false;
    return JSON.stringify(modelProfileDraft) !== JSON.stringify(savedSelectedProfile);
  }, [modelProfileDraft, selectedModelProfileId, savedSelectedProfile, newProfileBaselineJson]);
  modelDirtyRef.current = modelDirty;

  useEffect(() => {
    onReportDirty?.({ dirty: modelDirty, label: "模型配置" });
  }, [modelDirty, onReportDirty]);

  useEffect(() => {
    return () => {
      onReportDirty?.({ dirty: false, label: "模型配置" });
    };
  }, [onReportDirty]);

  const runWithModelDiscardGuard = (actionDesc: string, action: () => void) => {
    if (!modelDirtyRef.current) {
      action();
      return;
    }
    void confirmTheaterAction({
      title: "放弃模型配置修改？",
      message: `当前模型专属配置存在未保存的修改，${actionDesc}将放弃这些修改。确定继续？`,
      confirmLabel: "确定放弃",
      cancelLabel: "继续编辑",
    }).then((ok) => {
      if (ok) action();
    });
  };

  // Initialize Model Profile editor draft when opening "models" tab or switching target
  useEffect(() => {
    const targetKey = initialModelTarget?.model
      ? `${initialModelTarget.provider}::${initialModelTarget.model}`
      : null;
    if (targetKey && targetKey !== lastAppliedInitialTargetKeyRef.current) {
      lastAppliedInitialTargetKeyRef.current = targetKey;
      const matched = findMatchingModelProfile(
        modelProfiles,
        initialModelTarget!.provider,
        initialModelTarget!.model,
      );
      if (matched) {
        const sourceJson = JSON.stringify(matched);
        lastLoadedProfileRef.current = { id: matched.id, json: sourceJson };
        setSelectedModelProfileId(matched.id);
        setModelProfileDraft(JSON.parse(sourceJson));
      } else {
        const fresh = createEmptyModelProfile(
          initialModelTarget!.provider,
          initialModelTarget!.model,
        );
        const freshJson = JSON.stringify(fresh);
        lastLoadedProfileRef.current = { id: "__new__", json: freshJson };
        setNewProfileBaselineJson(freshJson);
        setSelectedModelProfileId("__new__");
        setModelProfileDraft(fresh);
      }
      return;
    }
    if (selectedModelProfileId === "__new__") return;
    if (selectedModelProfileId && modelProfiles.some((p) => p.id === selectedModelProfileId)) {
      const found = modelProfiles.find((p) => p.id === selectedModelProfileId);
      if (found) {
        const sourceJson = JSON.stringify(found);
        const sameLoaded = lastLoadedProfileRef.current?.id === found.id;
        if (sameLoaded) {
          if (modelDirtyRef.current) return;
          if (lastLoadedProfileRef.current?.json === sourceJson) return;
        }
        lastLoadedProfileRef.current = { id: found.id, json: sourceJson };
        setModelProfileDraft(JSON.parse(sourceJson));
      }
      return;
    }
    if (modelProfiles.length > 0) {
      const first = modelProfiles[0];
      const sourceJson = JSON.stringify(first);
      lastLoadedProfileRef.current = { id: first.id, json: sourceJson };
      setSelectedModelProfileId(first.id);
      setModelProfileDraft(JSON.parse(sourceJson));
    } else if (configuredModelEntries.length > 0 && !modelProfileDraft) {
      const fresh = createEmptyModelProfile(
        configuredModelEntries[0].provider,
        configuredModelEntries[0].model,
      );
      const freshJson = JSON.stringify(fresh);
      lastLoadedProfileRef.current = { id: "__new__", json: freshJson };
      setNewProfileBaselineJson(freshJson);
      setSelectedModelProfileId("__new__");
      setModelProfileDraft(fresh);
    }
  }, [initialModelTarget, modelProfiles, selectedModelProfileId, configuredModelEntries]);

  const handleSaveModelProfile = async () => {
    if (!modelProfileDraft || !modelProfileDraft.model.trim()) {
      showFlash("请填写模型 ID");
      return;
    }
    setBusy(true);
    try {
      const saved = await theaterApi.saveModelProfile(modelProfileDraft);
      const savedJson = JSON.stringify(saved);
      lastLoadedProfileRef.current = { id: saved.id, json: savedJson };
      setSelectedModelProfileId(saved.id);
      setModelProfileDraft(JSON.parse(savedJson));
      await reloadAll();
      showFlash(`已保存「${saved.displayName || saved.model}」专属配置`);
    } catch (err) {
      showFlash(`保存模型配置失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteModelProfile = async (id: string) => {
    if (!id) return;
    setBusy(true);
    try {
      await theaterApi.deleteModelProfile(id);
      lastLoadedProfileRef.current = null;
      setSelectedModelProfileId("");
      setModelProfileDraft(null);
      await reloadAll();
      showFlash("已删除该模型专属配置（恢复跟随预设）");
    } catch (err) {
      showFlash(`删除失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const routeSelectOptions = useMemo(() => {
    const out: Array<{ value: string; label: string }> = [];
    const seen = new Set<string>();
    for (const entry of configuredModelEntries) {
      const value = `${entry.provider}::${entry.model}`;
      if (seen.has(value)) continue;
      seen.add(value);
      out.push({
        value,
        label: entry.provider ? `${entry.provider} · ${entry.model}` : entry.model,
      });
    }
    return out;
  }, [configuredModelEntries]);

  const theaterDefaultRouteValue = useMemo(() => {
    const m = codexRuntimeConfig?.narrative_primary?.model?.trim() ?? "";
    const p = codexRuntimeConfig?.narrative_primary?.provider?.trim() ?? "";
    return m ? `${p}::${m}` : "__follow_global__";
  }, [codexRuntimeConfig?.narrative_primary]);

  const theaterAuxRouteValue = useMemo(() => {
    const m = codexRuntimeConfig?.memory_primary?.model?.trim() ?? "";
    const p = codexRuntimeConfig?.memory_primary?.provider?.trim() ?? "";
    return m ? `${p}::${m}` : "__follow_primary__";
  }, [codexRuntimeConfig?.memory_primary]);

  const handleSaveTheaterRoleRoute = async (
    roleKey: "narrative_primary" | "memory_primary",
    encodedValue: string,
  ) => {
    if (!codexRuntimeConfig) return;
    setBusy(true);
    try {
      const freshCfg =
        (await commandBus.getRuntimeConfig().catch(() => null)) ?? codexRuntimeConfig;
      const isClearing =
        encodedValue === "__follow_global__" || encodedValue === "__follow_primary__";
      const sepIdx = encodedValue.indexOf("::");
      const nextProvider = isClearing
        ? ""
        : sepIdx >= 0
          ? encodedValue.slice(0, sepIdx).trim()
          : "";
      const nextModel = isClearing
        ? ""
        : sepIdx >= 0
          ? encodedValue.slice(sepIdx + 2).trim()
          : encodedValue.trim();
      const nextCfg = {
        ...freshCfg,
        [roleKey]: {
          ...(freshCfg[roleKey] ?? {}),
          provider: nextProvider,
          model: nextModel,
        },
      };
      await commandBus.saveRuntimeConfig(nextCfg);
      setCodexRuntimeConfig(nextCfg);
      if (roleKey === "narrative_primary") {
        showFlash(
          nextModel
            ? `剧场默认主模型已设为 ${nextProvider ? `${nextProvider} / ` : ""}${nextModel}`
            : "剧场默认主模型已恢复沿用桌宠全局主模型",
        );
      } else {
        showFlash(
          nextModel
            ? `剧场副模型（记忆/意识/状态栏）已设为 ${nextProvider ? `${nextProvider} / ` : ""}${nextModel}`
            : "剧场副模型已清空（将回退至备用/主模型）",
        );
      }
    } catch (err) {
      showFlash(`保存默认模型路由失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3.5 md:overflow-hidden">
      {/* Compact Theater Default Main + Auxiliary Model Routing Strip */}
      {codexRuntimeConfig && (
        <div
          className={`${cardBg} flex shrink-0 flex-wrap items-center gap-x-4 gap-y-2 px-3 py-2 text-[12px]`}
        >
          <div className="flex min-w-[260px] flex-1 items-center gap-2">
            <span className="shrink-0 font-medium text-[#5C462E]">剧场默认主模型</span>
            <Select
              tone={selectTone}
              size="xs"
              disabled={busy}
              aria-label="剧场默认主模型"
              value={theaterDefaultRouteValue}
              onChange={(val) => void handleSaveTheaterRoleRoute("narrative_primary", val)}
              options={[
                {
                  value: "__follow_global__",
                  label: `沿用桌宠主模型（${codexRuntimeConfig.reason_primary?.model || "未配置"}）`,
                },
                ...routeSelectOptions,
              ]}
              className="min-w-0 flex-1 font-mono"
            />
          </div>
          <div className="flex min-w-[260px] flex-1 items-center gap-2">
            <span className="shrink-0 font-medium text-[#5C462E]">剧场副模型（杂活）</span>
            <Select
              tone={selectTone}
              size="xs"
              disabled={busy}
              aria-label="剧场副模型"
              value={theaterAuxRouteValue}
              onChange={(val) => void handleSaveTheaterRoleRoute("memory_primary", val)}
              options={[
                {
                  value: "__follow_primary__",
                  label: "未单独指定（自动回退备用/主模型）",
                },
                ...routeSelectOptions,
              ]}
              className="min-w-0 flex-1 font-mono"
            />
          </div>
          <span className="text-[11px] text-[#8A7557]">
            与桌宠日常模型（{codexRuntimeConfig.reason_primary?.model || "未配置"}）互不影响
          </span>
        </div>
      )}

      <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
      {/* Left: Saved Model Profiles + Quick-Add from Configured Models */}
      <div className={`${cardBg} flex min-h-0 flex-col p-2.5 gap-2`}>
        <GrimoireButton
          variant="seal"
          size="sm"
          onClick={() => {
            runWithModelDiscardGuard("新建模型专属配置", () => {
              const fresh = createEmptyModelProfile(
                initialModelTarget?.provider ?? codexRuntimeConfig?.reason_primary?.provider ?? "",
                initialModelTarget?.model ?? codexRuntimeConfig?.reason_primary?.model ?? "",
              );
              const freshJson = JSON.stringify(fresh);
              lastLoadedProfileRef.current = { id: "__new__", json: freshJson };
              setNewProfileBaselineJson(freshJson);
              setSelectedModelProfileId("__new__");
              setModelProfileDraft(fresh);
            });
          }}
          className="w-full"
        >
          + 新建模型专属配置
        </GrimoireButton>

        <div className="min-h-0 flex-1 space-y-2 overflow-y-auto pr-0.5">
          <div>
            <div className="mb-1 px-1 text-[12px] font-medium tracking-wider text-[#8C7554]">
              已保存档案 ({modelProfiles.length})
            </div>
            {modelProfiles.length === 0 ? (
              <div className="rounded-[7px] border border-dashed border-[#D8C5A0] px-2.5 py-2 text-[12px] text-[#8B7658]">
                尚未创建模型专属档案；所有模型目前统一使用当前叙事预设参数。
              </div>
            ) : (
              <div className="space-y-1.5">
                {modelProfiles.map((prof) => {
                  const active = selectedModelProfileId === prof.id;
                  const hasCustomPrice =
                    typeof prof.priceInputPerM === "number" ||
                    typeof prof.priceOutputPerM === "number";
                  return (
                    <button
                      key={prof.id}
                      type="button"
                      onClick={() => {
                        if (selectedModelProfileId === prof.id) return;
                        runWithModelDiscardGuard("切换模型档案", () => {
                          const sourceJson = JSON.stringify(prof);
                          lastLoadedProfileRef.current = { id: prof.id, json: sourceJson };
                          setSelectedModelProfileId(prof.id);
                          setModelProfileDraft(JSON.parse(sourceJson));
                        });
                      }}
                      className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors cursor-pointer ${
                        active
                          ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                          : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                      }`}
                    >
                      <div className="flex items-center gap-1.5">
                        <TheaterVendorLogo
                          provider={prof.provider}
                          model={prof.model}
                          vendorOverride={prof.vendorLogo}
                          className="h-3.5 w-3.5 shrink-0 text-[#6B5439]"
                        />
                        <span className="truncate text-[13px] font-medium text-[#2C2116]">
                          {prof.displayName || formatShortModelName(prof.model)}
                        </span>
                      </div>
                      <div className="mt-1 flex flex-wrap items-center gap-1 text-[11.5px]">
                        <span className="truncate max-w-[140px] font-mono text-[#8A7557]">
                          {prof.provider || "任意渠道"}
                        </span>
                        {prof.maxTokens && (
                          <span className="rounded bg-[#EAE0CE] px-1.5 py-0.5 font-mono text-[#5B4730]">
                            {prof.maxTokens}t
                          </span>
                        )}
                        {hasCustomPrice && (
                          <span className="rounded bg-[#E6F1EB] px-1.5 py-0.5 text-[#2E5641]">
                            自定单价
                          </span>
                        )}
                      </div>
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {configuredModelEntries.length > 0 && (
            <div className="border-t border-[#E6D7BA] pt-2">
              <div className="mb-1 px-1 text-[12px] font-medium tracking-wider text-[#8C7554]">
                从已配置模型快速创建
              </div>
              <div className="space-y-1">
                {configuredModelEntries.slice(0, 14).map((entry) => {
                  const existing = findMatchingModelProfile(
                    modelProfiles,
                    entry.provider,
                    entry.model,
                  );
                  return (
                    <button
                      key={`${entry.provider}::${entry.model}`}
                      type="button"
                      onClick={() => {
                        if (existing && selectedModelProfileId === existing.id) return;
                        runWithModelDiscardGuard("切换模型配置", () => {
                          if (existing) {
                            const sourceJson = JSON.stringify(existing);
                            lastLoadedProfileRef.current = { id: existing.id, json: sourceJson };
                            setSelectedModelProfileId(existing.id);
                            setModelProfileDraft(JSON.parse(sourceJson));
                          } else {
                            const fresh = createEmptyModelProfile(entry.provider, entry.model);
                            const freshJson = JSON.stringify(fresh);
                            lastLoadedProfileRef.current = { id: "__new__", json: freshJson };
                            setNewProfileBaselineJson(freshJson);
                            setSelectedModelProfileId("__new__");
                            setModelProfileDraft(fresh);
                          }
                        });
                      }}
                      className="flex w-full items-center justify-between gap-1.5 rounded-[7px] border border-transparent px-2 py-1.5 text-left text-[12px] text-[#5B4935] hover:border-[#D9C7A3] hover:bg-[#FAF2E1] cursor-pointer"
                    >
                      <div className="flex min-w-0 items-center gap-1.5">
                        <TheaterVendorLogo
                          provider={entry.provider}
                          model={entry.model}
                          vendorOverride={existing?.vendorLogo}
                          className="h-3.5 w-3.5 shrink-0 opacity-75"
                        />
                        <span className="truncate font-mono">{entry.model}</span>
                      </div>
                      <span className="shrink-0 text-[11.5px] text-[#8E7654]">
                        {existing ? "已配置" : "+ 新建"}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Right: Dedicated Model Profile Editor */}
      {modelProfileDraft ? (
        <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#DECBA8] bg-[#F4E9D6]/65 px-4 py-2.5">
            <div className="flex items-center gap-2.5 min-w-0">
              <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[3px] border border-[#C8AE82] bg-[#FCF8EE] text-[#5E4831]">
                <TheaterVendorLogo
                  provider={modelProfileDraft.provider}
                  model={modelProfileDraft.model}
                  vendorOverride={modelProfileDraft.vendorLogo}
                  className="h-4 w-4"
                />
              </span>
              <div className="min-w-0">
                <div className="truncate text-[14px] font-semibold text-[#2B2015]">
                  {modelProfileDraft.displayName || modelProfileDraft.model || "新建模型专属配置"}
                </div>
                <div className="text-[12px] text-[#857054]">
                  仅填需要区别于当前预设的项；留空即自动跟随预设
                </div>
              </div>
            </div>
            <div className="flex items-center gap-2">
              {modelDirty && (
                <span className="rounded-full border border-[#C67B5C]/55 bg-[#FBF0EA] px-2 py-0.5 text-[12px] font-medium text-[#8C3726]">
                  未保存
                </span>
              )}
              {modelProfileDraft.id && (
                <GrimoireButton
                  variant="danger"
                  size="sm"
                  disabled={busy}
                  onClick={() => void handleDeleteModelProfile(modelProfileDraft.id)}
                >
                  删除档案
                </GrimoireButton>
              )}
              <GrimoireButton
                variant="seal"
                size="md"
                disabled={busy}
                onClick={() => void handleSaveModelProfile()}
              >
                {busy ? "保存中…" : modelDirty ? "保存模型配置 *" : "保存模型配置"}
              </GrimoireButton>
            </div>
          </div>

          {/* Engraved Sub-Tab Switcher (`核心` | `采样与协议`) */}
          <div className="flex items-center justify-between gap-3 border-b border-[#DECBA8] px-4 pt-2">
            <div className="grimoire-subtab-bar border-b-0">
              <button
                type="button"
                onClick={() => setModelSubTab("core")}
                className={`grimoire-subtab ${modelSubTab === "core" ? "active" : ""}`}
              >
                <span className="text-[11.5px]">◆</span>
                核心配置与单价
              </button>
              <button
                type="button"
                onClick={() => setModelSubTab("overrides")}
                className={`grimoire-subtab ${modelSubTab === "overrides" ? "active" : ""}`}
              >
                <span className="text-[11.5px]">✦</span>
                采样与协议覆盖
              </button>
            </div>
            <span className="pb-1.5 text-[12px] text-[#846E50]">
              {(() => {
                const count = [
                  modelProfileDraft.temperature,
                  modelProfileDraft.topP,
                  modelProfileDraft.topK,
                  modelProfileDraft.frequencyPenalty,
                  modelProfileDraft.presencePenalty,
                  modelProfileDraft.contextBudgetChars,
                  modelProfileDraft.contextBudgetTokens,
                  modelProfileDraft.roleMergeStrategy,
                  modelProfileDraft.prefillMode,
                  modelProfileDraft.includeStreamUsage,
                ].filter((v) => v !== null && v !== undefined).length;
                return count > 0 ? `已自定义 ${count} 项微调覆盖` : "采样与协议均跟随预设";
              })()}
            </span>
          </div>

          <div className="min-h-0 flex-1 overflow-y-auto p-4 space-y-5">
            {modelSubTab === "core" ? (
              <>
                {/* Core 1: Identity & Emblem */}
                <div className="space-y-2.5">
                  <div className="grimoire-section-rule">
                    <span>I</span>
                    <span>模型识别与徽记</span>
                  </div>
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        渠道 Provider（留空=任意）
                      </label>
                      <input
                        className={inputCls}
                        value={modelProfileDraft.provider}
                        placeholder="例如 Gemini / Ortensia"
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            provider: e.target.value,
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        模型 ID（必填）
                      </label>
                      <input
                        className={`${inputCls} font-mono`}
                        value={modelProfileDraft.model}
                        placeholder="例如 gemini-4-argon"
                        onChange={(e) =>
                          setModelProfileDraft({ ...modelProfileDraft, model: e.target.value })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        顶栏简称（可选）
                      </label>
                      <input
                        className={inputCls}
                        value={modelProfileDraft.displayName ?? ""}
                        placeholder="留空则自动精简原名"
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            displayName: e.target.value.trim() ? e.target.value : null,
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        厂商线稿 Logo
                      </label>
                      <Select
                        tone={selectTone}
                        size="sm"
                        aria-label="厂商线稿 Logo"
                        value={modelProfileDraft.vendorLogo ?? ""}
                        onChange={(val) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            vendorLogo: val || null,
                          })
                        }
                        options={[
                          { value: "", label: "自动识别" },
                          ...MODEL_VENDOR_OPTIONS.map((opt) => ({
                            value: opt.id,
                            label: opt.label,
                          })),
                        ]}
                      />
                    </div>
                  </div>
                </div>

                {/* Core 2: Thinking & Output Limit */}
                <div className="space-y-2.5">
                  <div className="grimoire-section-rule">
                    <span>II</span>
                    <span>思考模式与输出篇幅覆盖</span>
                  </div>
                  <div className="grid grid-cols-1 gap-4 md:grid-cols-[236px_minmax(0,1fr)]">
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        思考模式（Thinking）
                      </label>
                      <Select
                        tone={selectTone}
                        size="sm"
                        aria-label="思考模式"
                        value={modelProfileDraft.thinkingMode ?? ""}
                        onChange={(val) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            thinkingMode: val || null,
                          })
                        }
                        options={[
                          { value: "", label: "跟随接口默认（推荐）" },
                          { value: "enabled", label: "强制开启 (enabled)" },
                          { value: "disabled", label: "强制关闭 (disabled)" },
                        ]}
                      />
                      <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                        Gemini 3/4 建议保持跟随默认
                      </div>
                    </div>
                    <div>
                      <div className="mb-1 flex items-center justify-between gap-2">
                        <label className="text-[12.5px] font-medium text-[#6B573F]">
                          最大输出 Token 覆盖
                        </label>
                        <span className="text-[12px] text-[#8D7759]">
                          {modelProfileDraft.maxTokens
                            ? `已覆盖为 ${modelProfileDraft.maxTokens}`
                            : "当前跟随叙事预设"}
                        </span>
                      </div>
                      <div className="flex flex-wrap items-center gap-1.5">
                        {[null, 2048, 4096, 8192, 16384].map((val) => {
                          const active = (modelProfileDraft.maxTokens ?? null) === val;
                          return (
                            <button
                              key={val === null ? "follow" : val}
                              type="button"
                              onClick={() =>
                                setModelProfileDraft({ ...modelProfileDraft, maxTokens: val })
                              }
                              className={`grimoire-choice-plate px-2.5 py-1 text-[12.5px] ${
                                active ? "active text-[#7C2432] font-medium" : "text-[#584530]"
                              }`}
                            >
                              {val === null ? "跟随预设" : `${val / 1024}k`}
                            </button>
                          );
                        })}
                        <input
                          type="number"
                          className={`${inputCls} !w-24 font-mono text-right`}
                          placeholder="自定义"
                          value={modelProfileDraft.maxTokens ?? ""}
                          onChange={(e) =>
                            setModelProfileDraft({
                              ...modelProfileDraft,
                              maxTokens: parseOptionalInt(e.target.value),
                            })
                          }
                        />
                      </div>
                    </div>
                  </div>
                </div>

                {/* Core 3: Custom Relay Pricing & Notes */}
                <div className="space-y-2.5">
                  <div className="grimoire-section-rule">
                    <span>III</span>
                    <span>中转站单价（每 1M Token · 可选）</span>
                  </div>
                  <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">报价币种</label>
                      <Select
                        tone={selectTone}
                        size="sm"
                        aria-label="报价币种"
                        value={modelProfileDraft.priceCurrency ?? "USD"}
                        onChange={(val) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            priceCurrency: val as "USD" | "CNY",
                          })
                        }
                        options={[
                          { value: "USD", label: "美元 (USD $)" },
                          { value: "CNY", label: "人民币 (CNY ¥)" },
                        ]}
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        输入单价 / 1M
                      </label>
                      <input
                        type="number"
                        step="0.01"
                        className={`${inputCls} font-mono`}
                        placeholder="内置参考价"
                        value={modelProfileDraft.priceInputPerM ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            priceInputPerM: parseOptionalNum(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        缓存命中 / 1M
                      </label>
                      <input
                        type="number"
                        step="0.01"
                        className={`${inputCls} font-mono`}
                        placeholder="默认输入价 25%"
                        value={modelProfileDraft.priceCachedInputPerM ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            priceCachedInputPerM: parseOptionalNum(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        输出单价 / 1M
                      </label>
                      <input
                        type="number"
                        step="0.01"
                        className={`${inputCls} font-mono`}
                        placeholder="内置参考价"
                        value={modelProfileDraft.priceOutputPerM ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            priceOutputPerM: parseOptionalNum(e.target.value),
                          })
                        }
                      />
                    </div>
                  </div>
                  <div>
                    <label className="text-[12.5px] font-medium text-[#7A664C]">模型手记</label>
                    <input
                      className={inputCls}
                      value={modelProfileDraft.notes}
                      placeholder="记录此模型适合的文风、中转站特点或注意事项…"
                      onChange={(e) =>
                        setModelProfileDraft({ ...modelProfileDraft, notes: e.target.value })
                      }
                    />
                  </div>
                </div>
              </>
            ) : (
              /* Overrides Tab: Optional Sampling & Protocol Compatibility */
              <div className="space-y-5">
                <div className="space-y-2.5">
                  <div className="grimoire-section-rule">
                    <span>I</span>
                    <span>采样覆盖（留空 = 沿用当前叙事预设）</span>
                  </div>
                  <div className="grid grid-cols-2 gap-3.5 sm:grid-cols-3">
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        上下文预算（字符）
                      </label>
                      <input
                        type="number"
                        className={`${inputCls} font-mono`}
                        placeholder="跟随预设 (24000)"
                        value={modelProfileDraft.contextBudgetChars ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            contextBudgetChars: parseOptionalInt(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        上下文预算（Token）
                      </label>
                      <input
                        type="number"
                        step="1000"
                        min="1000"
                        className={`${inputCls} font-mono`}
                        placeholder="跟随预设"
                        value={modelProfileDraft.contextBudgetTokens ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            contextBudgetTokens: parseOptionalInt(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        Temperature
                      </label>
                      <input
                        type="number"
                        step="0.05"
                        className={`${inputCls} font-mono`}
                        placeholder="跟随预设"
                        value={modelProfileDraft.temperature ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            temperature: parseOptionalNum(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">Top P</label>
                      <input
                        type="number"
                        step="0.02"
                        className={`${inputCls} font-mono`}
                        placeholder="跟随预设"
                        value={modelProfileDraft.topP ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            topP: parseOptionalNum(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">Top K</label>
                      <input
                        type="number"
                        className={`${inputCls} font-mono`}
                        placeholder="跟随预设"
                        value={modelProfileDraft.topK ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            topK: parseOptionalInt(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        Frequency Penalty
                      </label>
                      <input
                        type="number"
                        step="0.05"
                        className={`${inputCls} font-mono`}
                        placeholder="跟随预设"
                        value={modelProfileDraft.frequencyPenalty ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            frequencyPenalty: parseOptionalNum(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#6B573F]">
                        Presence Penalty
                      </label>
                      <input
                        type="number"
                        step="0.05"
                        className={`${inputCls} font-mono`}
                        placeholder="跟随预设"
                        value={modelProfileDraft.presencePenalty ?? ""}
                        onChange={(e) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            presencePenalty: parseOptionalNum(e.target.value),
                          })
                        }
                      />
                    </div>
                  </div>
                </div>

                <div className="space-y-2.5">
                  <div className="grimoire-section-rule">
                    <span>II</span>
                    <span>接口协议兼容（中转站 / 特殊模型）</span>
                  </div>
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        消息角色合并策略
                      </label>
                      <Select
                        tone={selectTone}
                        size="sm"
                        aria-label="模型专属消息角色合并策略"
                        value={modelProfileDraft.roleMergeStrategy ?? ""}
                        onChange={(val) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            roleMergeStrategy: (val || null) as TheaterRoleMergeStrategy | null,
                          })
                        }
                        options={[
                          { value: "", label: "跟随叙事预设" },
                          { value: "native", label: "保持原生多角色（保留尾部 system 破甲）" },
                          {
                            value: "merge_consecutive",
                            label: "合并相邻同角色（降级尾部 system）",
                          },
                          { value: "strict_alternating", label: "严格 User/Assistant 交替" },
                        ]}
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        Assistant Prefill 策略
                      </label>
                      <Select
                        tone={selectTone}
                        size="sm"
                        aria-label="模型专属 Assistant Prefill 策略"
                        value={modelProfileDraft.prefillMode ?? ""}
                        onChange={(val) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            prefillMode: (val || null) as TheaterPrefillMode | null,
                          })
                        }
                        options={[
                          { value: "", label: "跟随叙事预设" },
                          { value: "disabled", label: "强制禁用 Prefill" },
                          { value: "assistant_message", label: "尾部 Assistant 续写" },
                          { value: "fallback_user_hint", label: "降级为 User 引导句" },
                        ]}
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        流式 Usage 请求字段
                      </label>
                      <Select
                        tone={selectTone}
                        size="sm"
                        aria-label="流式 Usage 请求字段"
                        value={
                          modelProfileDraft.includeStreamUsage === null ||
                          modelProfileDraft.includeStreamUsage === undefined
                            ? ""
                            : modelProfileDraft.includeStreamUsage
                              ? "true"
                              : "false"
                        }
                        onChange={(val) =>
                          setModelProfileDraft({
                            ...modelProfileDraft,
                            includeStreamUsage: val === "" ? null : val === "true",
                          })
                        }
                        options={[
                          { value: "", label: "默认开启（失败自动降级）" },
                          { value: "true", label: "始终附带 stream_options" },
                          { value: "false", label: "禁用（老中转站防报错）" },
                        ]}
                      />
                    </div>
                  </div>
                </div>
              </div>
            )}
          </div>
        </div>
      ) : (
        <div
          className={`${cardBg} flex flex-1 items-center justify-center text-[13px] text-[#7D6A50]`}
        >
          在左侧选择已有模型档案，或点击「+ 新建模型专属配置」为指定模型定制参数与中转站单价。
        </div>
      )}
      </div>
    </div>
  );
}
