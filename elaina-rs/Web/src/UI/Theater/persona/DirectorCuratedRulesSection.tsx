import React, { useEffect, useMemo, useState } from "react";
import {
  WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD,
  theaterApi,
  type WorldAudienceScope,
  type WorldCuratedRule,
} from "../../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../../Grimoire/GrimoireControls";
import { Select } from "../../ui/select";
import { theaterSessionStore, useTheaterSessionStore } from "../stores/theaterSessionStore";
import { theaterFoley } from "../theaterFoley";
import {
  PencilIcon,
  PlusIcon,
  Trash2Icon,
  XIcon,
} from "../TheaterIcons";

interface WorldRuleDraft {
  id: string;
  cardRevision: string;
  title: string;
  premiseAId: string;
  premiseASourceId: string;
  premiseAText: string;
  premiseBId: string;
  premiseBSourceId: string;
  premiseBText: string;
  audience: WorldAudienceScope;
  place: string;
  era: string;
  triggersRaw: string;
  weakestConsequence: string;
  invalidatingEvidenceRaw: string;
  enabled: boolean;
  approvedByDirector: boolean;
}

function createEmptyWorldRuleDraft(defaultCardRevision: string): WorldRuleDraft {
  const id = `world_rule_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
  return {
    id,
    cardRevision: defaultCardRevision,
    title: "",
    premiseAId: `${id}_a`,
    premiseASourceId: "",
    premiseAText: "",
    premiseBId: `${id}_b`,
    premiseBSourceId: "",
    premiseBText: "",
    audience: "public",
    place: "",
    era: "",
    triggersRaw: "",
    weakestConsequence: "",
    invalidatingEvidenceRaw: "",
    enabled: true,
    approvedByDirector: true,
  };
}

function worldRuleToDraft(rule: WorldCuratedRule): WorldRuleDraft {
  return {
    id: rule.id,
    cardRevision: rule.cardRevision ?? "",
    title: rule.title ?? "",
    premiseAId: rule.premiseA?.id || `${rule.id}_a`,
    premiseASourceId: rule.premiseA?.sourceId ?? "",
    premiseAText: rule.premiseA?.text ?? "",
    premiseBId: rule.premiseB?.id || `${rule.id}_b`,
    premiseBSourceId: rule.premiseB?.sourceId ?? "",
    premiseBText: rule.premiseB?.text ?? "",
    audience: rule.scope?.audience === "restricted" ? "restricted" : "public",
    place: rule.scope?.place ?? "",
    era: rule.scope?.era ?? "",
    triggersRaw: (rule.triggers ?? []).join(", "),
    weakestConsequence: rule.weakestConsequence ?? "",
    invalidatingEvidenceRaw: (rule.invalidatingEvidence ?? []).join(", "),
    enabled: Boolean(rule.enabled),
    approvedByDirector: Boolean(rule.approvedByDirector),
  };
}

function splitCommaList(raw: string): string[] {
  return raw
    .split(/[,，\n]/)
    .map((s) => s.trim())
    .filter(Boolean);
}

function countUnicodeScalars(text: string): number {
  return Array.from(text).length;
}

export interface DirectorCuratedRulesSectionProps {
  activeSessionId: string;
  activeCardId: string;
  defaultCardRevision: string;
  onShowNotice: (msg: string) => void;
}

export const DirectorCuratedRulesSection: React.FC<DirectorCuratedRulesSectionProps> = ({
  activeSessionId,
  activeCardId,
  defaultCardRevision,
  onShowNotice,
}) => {
  const theaterSnapshot = useTheaterSessionStore((s) => s.theaterSnapshot);

  const storeCardWorldRules = useMemo<WorldCuratedRule[]>(() => {
    if (!activeCardId) return [];
    const raw = theaterSnapshot?.cardWorldInferenceRules?.[activeCardId];
    return Array.isArray(raw)
      ? raw.slice(0, WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD)
      : [];
  }, [theaterSnapshot?.cardWorldInferenceRules, activeCardId]);

  const [worldRules, setWorldRules] = useState<WorldCuratedRule[]>(storeCardWorldRules);
  const [worldRulesExpanded, setWorldRulesExpanded] = useState(false);
  const [worldRulesSaving, setWorldRulesSaving] = useState(false);
  const [worldRuleDraft, setWorldRuleDraft] = useState<WorldRuleDraft | null>(null);
  const [editingWorldRuleId, setEditingWorldRuleId] = useState<string | null>(null);
  const [worldRuleFormError, setWorldRuleFormError] = useState<string | null>(null);

  useEffect(() => {
    setWorldRules(storeCardWorldRules);
  }, [activeCardId, storeCardWorldRules]);

  useEffect(() => {
    setWorldRulesExpanded(false);
    setWorldRuleDraft(null);
    setEditingWorldRuleId(null);
    setWorldRuleFormError(null);
  }, [activeSessionId]);

  const persistCardWorldRules = async (
    nextRules: WorldCuratedRule[],
    successNotice: string,
  ): Promise<boolean> => {
    if (!activeCardId || worldRulesSaving) return false;
    const capped = nextRules.slice(0, WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD);
    setWorldRulesSaving(true);
    setWorldRuleFormError(null);
    try {
      const res = await theaterApi.setCardWorldRules({
        cardId: activeCardId,
        rules: capped,
      });
      const committed = Array.isArray(res?.rules)
        ? res.rules.slice(0, WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD)
        : capped;
      setWorldRules(committed);
      const handlers = theaterSessionStore.getHandlers();
      handlers.setTheaterSnapshot((prev) => {
        if (!prev) return prev;
        return {
          ...prev,
          cardWorldInferenceRules: res?.cardWorldInferenceRules ?? {
            ...(prev.cardWorldInferenceRules ?? {}),
            [activeCardId]: committed,
          },
        };
      });
      onShowNotice(successNotice);
      return true;
    } catch (err) {
      const msg = String(err);
      setWorldRuleFormError(`保存失败：${msg}`);
      onShowNotice(`保存世界规律失败：${msg}`);
      return false;
    } finally {
      setWorldRulesSaving(false);
    }
  };

  const handleOpenAddWorldRule = () => {
    if (worldRules.length >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD) {
      onShowNotice(`每张角色卡最多保存 ${WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD} 条世界规律`);
      return;
    }
    theaterFoley.playClick("soft");
    setWorldRulesExpanded(true);
    setEditingWorldRuleId(null);
    setWorldRuleFormError(null);
    setWorldRuleDraft(createEmptyWorldRuleDraft(defaultCardRevision));
  };

  const handleOpenEditWorldRule = (rule: WorldCuratedRule) => {
    theaterFoley.playClick("soft");
    setWorldRulesExpanded(true);
    setEditingWorldRuleId(rule.id);
    setWorldRuleFormError(null);
    setWorldRuleDraft(worldRuleToDraft(rule));
  };

  const handleSaveWorldRuleDraft = async () => {
    if (!worldRuleDraft) return;
    const title = worldRuleDraft.title.trim();
    const premiseASourceId = worldRuleDraft.premiseASourceId.trim();
    const premiseAText = worldRuleDraft.premiseAText.trim();
    const premiseBSourceId = worldRuleDraft.premiseBSourceId.trim();
    const premiseBText = worldRuleDraft.premiseBText.trim();
    const weakestConsequence = worldRuleDraft.weakestConsequence.trim();

    if (!title) {
      setWorldRuleFormError("请填写规律标题。");
      return;
    }
    if (!premiseASourceId || !premiseAText || !premiseBSourceId || !premiseBText) {
      setWorldRuleFormError("前提 A 与前提 B 均须填写来源 ID 与具体内容。");
      return;
    }
    if (premiseASourceId === premiseBSourceId) {
      setWorldRuleFormError("前提 A 与前提 B 必须来自两个独立来源（来源 ID 不可相同）。");
      return;
    }
    if (!weakestConsequence) {
      setWorldRuleFormError("请填写最弱具体后果（供场景观测，≤120 字）。");
      return;
    }

    const nextRule: WorldCuratedRule = {
      id: worldRuleDraft.id.trim() || `world_rule_${Date.now().toString(36)}`,
      cardRevision: worldRuleDraft.cardRevision.trim() || defaultCardRevision,
      title,
      premiseA: {
        id: worldRuleDraft.premiseAId.trim() || `${worldRuleDraft.id}_a`,
        sourceId: premiseASourceId,
        text: premiseAText,
      },
      premiseB: {
        id: worldRuleDraft.premiseBId.trim() || `${worldRuleDraft.id}_b`,
        sourceId: premiseBSourceId,
        text: premiseBText,
      },
      scope: {
        audience: worldRuleDraft.audience,
        ...(worldRuleDraft.place.trim() ? { place: worldRuleDraft.place.trim() } : {}),
        ...(worldRuleDraft.era.trim() ? { era: worldRuleDraft.era.trim() } : {}),
      },
      triggers: splitCommaList(worldRuleDraft.triggersRaw),
      weakestConsequence,
      invalidatingEvidence: splitCommaList(worldRuleDraft.invalidatingEvidenceRaw),
      enabled: worldRuleDraft.enabled,
      approvedByDirector: worldRuleDraft.approvedByDirector,
    };

    const isEditing = editingWorldRuleId !== null;
    if (!isEditing && worldRules.length >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD) {
      setWorldRuleFormError(
        `已达每卡上限（最多 ${WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD} 条）。`,
      );
      return;
    }

    const nextList = isEditing
      ? worldRules.map((r) => (r.id === editingWorldRuleId ? nextRule : r))
      : [...worldRules, nextRule];

    const ok = await persistCardWorldRules(
      nextList,
      isEditing ? `已更新世界规律「${title}」` : `已新增世界规律「${title}」`,
    );
    if (ok) {
      setWorldRuleDraft(null);
      setEditingWorldRuleId(null);
    }
  };

  const handleToggleWorldRuleField = async (
    ruleId: string,
    field: "enabled" | "approvedByDirector",
  ) => {
    const target = worldRules.find((r) => r.id === ruleId);
    if (!target) return;
    const nextVal = !target[field];
    const nextList = worldRules.map((r) =>
      r.id === ruleId ? { ...r, [field]: nextVal } : r,
    );
    await persistCardWorldRules(
      nextList,
      field === "enabled"
        ? nextVal
          ? `已启用规律「${target.title}」`
          : `已停用规律「${target.title}」`
        : nextVal
          ? `已确认规律「${target.title}」`
          : `已取消导演确认「${target.title}」`,
    );
  };

  const handleDeleteWorldRule = async (rule: WorldCuratedRule) => {
    const nextList = worldRules.filter((r) => r.id !== rule.id);
    const ok = await persistCardWorldRules(nextList, `已删除世界规律「${rule.title}」`);
    if (ok && editingWorldRuleId === rule.id) {
      setWorldRuleDraft(null);
      setEditingWorldRuleId(null);
    }
  };

  return (
    <>
          {/* ================================================================ */}
          {/* W2b COLLAPSIBLE DIRECTOR CURATED WORLD RULES (<=16 / card, Director-only) */}
          {/* ================================================================ */}
          <div
            data-testid="director-world-curated-rules"
            className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3 space-y-2.5"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <button
                type="button"
                aria-expanded={worldRulesExpanded}
                data-testid="director-world-rules-toggle"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setWorldRulesExpanded((v) => !v);
                }}
                className="flex min-w-0 flex-1 items-center justify-between gap-2 text-left cursor-pointer"
              >
                <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                  <span className="font-semibold text-[13px] text-[#2F231D]">
                    世界规律（导演确认 · 最多 16 条）
                  </span>
                  <span className="grimoire-stamp indigo !py-0.5 !px-1.5 !text-[10.5px]">
                    {worldRules.length}/{WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD}
                  </span>
                </div>
                <span className="shrink-0 text-[11.5px] text-[#7D6A50]">
                  {worldRulesExpanded ? "收起 ▲" : "展开 ▼"}
                </span>
              </button>

              <GrimoireButton
                variant="parchment"
                size="sm"
                disabled={
                  worldRulesSaving ||
                  worldRules.length >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD
                }
                onClick={handleOpenAddWorldRule}
              >
                <span className="inline-flex items-center gap-1">
                  <PlusIcon className="h-3.5 w-3.5" />
                  <span>
                    {worldRules.length >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD
                      ? `已达 ${WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD} 条上限`
                      : "新增规律"}
                  </span>
                </span>
              </GrimoireButton>
            </div>

            {worldRulesExpanded && (
              <div className="space-y-3 border-t border-[#E4D3B3] pt-2.5">
                <p className="text-[11.5px] leading-relaxed text-[#6E5C48]">
                  仅在开启「世界细节（本地试验）」且两项前提来源均有效、未被反证作废时触发；每条须由导演确认，且完全不额外调用模型。
                </p>

                {worldRuleFormError && (
                  <div className="rounded-lg border border-[#9E3B49]/45 bg-[#F8E7E2] px-2.5 py-1.5 text-[11.5px] text-[#7A2A34]">
                    {worldRuleFormError}
                  </div>
                )}

                {/* Add / Edit Rule Form (Mobile single-column friendly) */}
                {worldRuleDraft && (
                  <div
                    data-testid="director-world-rule-editor"
                    className="rounded-xl border border-[#38487E]/45 bg-[#FBF6EA] p-3 space-y-2.5"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-semibold text-[12.5px] text-[#38487E]">
                        {editingWorldRuleId ? "编辑世界规律" : "新增世界规律"}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          setWorldRuleDraft(null);
                          setEditingWorldRuleId(null);
                          setWorldRuleFormError(null);
                        }}
                        aria-label="取消编辑世界规律"
                        className="inline-flex h-6 w-6 items-center justify-center rounded border border-[#D4C09B] bg-[#FFFDF8] text-[#6E5C48] hover:text-[#2F231D] cursor-pointer"
                      >
                        <XIcon className="h-3.5 w-3.5" />
                      </button>
                    </div>

                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-[minmax(0,1fr)_120px]">
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">规律标题</span>
                        <input
                          type="text"
                          value={worldRuleDraft.title}
                          onChange={(e) =>
                            setWorldRuleDraft((d) => (d ? { ...d, title: e.target.value } : d))
                          }
                          placeholder="如：长寿族目击者与古战史料"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">卡修订版</span>
                        <input
                          type="text"
                          value={worldRuleDraft.cardRevision}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, cardRevision: e.target.value } : d,
                            )
                          }
                          placeholder={defaultCardRevision}
                          className="grimoire-ledger-input w-full !py-1.5 font-mono text-[12px]"
                        />
                      </label>
                    </div>

                    <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                      <div className="rounded-lg border border-[#DECBA8] bg-[#FFFDF8] p-2.5 space-y-1.5">
                        <div className="text-[11.5px] font-semibold text-[#38487E]">前提 A</div>
                        <input
                          type="text"
                          value={worldRuleDraft.premiseASourceId}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, premiseASourceId: e.target.value } : d,
                            )
                          }
                          placeholder="来源 ID（如 lore_war_500y）"
                          aria-label="前提 A 来源 ID"
                          className="grimoire-ledger-input w-full !py-1 font-mono text-[11.5px]"
                        />
                        <textarea
                          rows={2}
                          value={worldRuleDraft.premiseAText}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, premiseAText: e.target.value } : d,
                            )
                          }
                          placeholder="前提 A 事实陈述…"
                          aria-label="前提 A 内容"
                          className="grimoire-ledger-area w-full p-2 text-[12px]"
                        />
                      </div>

                      <div className="rounded-lg border border-[#DECBA8] bg-[#FFFDF8] p-2.5 space-y-1.5">
                        <div className="text-[11.5px] font-semibold text-[#7A541C]">前提 B</div>
                        <input
                          type="text"
                          value={worldRuleDraft.premiseBSourceId}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, premiseBSourceId: e.target.value } : d,
                            )
                          }
                          placeholder="来源 ID（如 lore_longevity）"
                          aria-label="前提 B 来源 ID"
                          className="grimoire-ledger-input w-full !py-1 font-mono text-[11.5px]"
                        />
                        <textarea
                          rows={2}
                          value={worldRuleDraft.premiseBText}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, premiseBText: e.target.value } : d,
                            )
                          }
                          placeholder="前提 B 事实陈述（须独立于前提 A）…"
                          aria-label="前提 B 内容"
                          className="grimoire-ledger-area w-full p-2 text-[12px]"
                        />
                      </div>
                    </div>

                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">可见范围</span>
                        <Select
                          tone="auto"
                          size="sm"
                          aria-label="世界规律可见范围"
                          value={worldRuleDraft.audience}
                          onChange={(val) =>
                            setWorldRuleDraft((d) =>
                              d
                                ? {
                                    ...d,
                                    audience: val === "restricted" ? "restricted" : "public",
                                  }
                                : d,
                            )
                          }
                          options={[
                            { value: "public", label: "公开 (public)" },
                            { value: "restricted", label: "受限 (restricted)" },
                          ]}
                        />
                      </label>
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">
                          地点（可选）
                        </span>
                        <input
                          type="text"
                          value={worldRuleDraft.place}
                          onChange={(e) =>
                            setWorldRuleDraft((d) => (d ? { ...d, place: e.target.value } : d))
                          }
                          placeholder="如：档案馆"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">
                          时代（可选）
                        </span>
                        <input
                          type="text"
                          value={worldRuleDraft.era}
                          onChange={(e) =>
                            setWorldRuleDraft((d) => (d ? { ...d, era: e.target.value } : d))
                          }
                          placeholder="如：战后第五世纪"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                    </div>

                    <label className="block space-y-1">
                      <div className="flex items-center justify-between gap-2 text-[11.5px]">
                        <span className="font-medium text-[#5D4A35]">
                          最弱具体后果（不替角色决定，仅提供可观测事实）
                        </span>
                        <span
                          className={`font-mono ${
                            countUnicodeScalars(worldRuleDraft.weakestConsequence) > 120
                              ? "font-semibold text-[#9E3B49]"
                              : "text-[#7D6A50]"
                          }`}
                        >
                          {countUnicodeScalars(worldRuleDraft.weakestConsequence)}/120 字
                        </span>
                      </div>
                      <textarea
                        rows={2}
                        value={worldRuleDraft.weakestConsequence}
                        onChange={(e) =>
                          setWorldRuleDraft((d) =>
                            d ? { ...d, weakestConsequence: e.target.value } : d,
                          )
                        }
                        placeholder="如：史学家可尝试向长寿族求证亲历者记忆，但具体证人是否存在与可靠性仍未知。"
                        className="grimoire-ledger-area w-full p-2 text-[12px]"
                      />
                    </label>

                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">
                          触发词（逗号分隔）
                        </span>
                        <input
                          type="text"
                          value={worldRuleDraft.triggersRaw}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, triggersRaw: e.target.value } : d,
                            )
                          }
                          placeholder="如：古战, 史料, 档案馆"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">
                          作废反证（逗号分隔，出现即自动失效）
                        </span>
                        <input
                          type="text"
                          value={worldRuleDraft.invalidatingEvidenceRaw}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, invalidatingEvidenceRaw: e.target.value } : d,
                            )
                          }
                          placeholder="如：长寿族全部迁离, 史料已焚毁"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                    </div>

                    <div className="rounded-lg border border-dashed border-[#C5A265] bg-[#FFFDF8] px-2.5 py-1.5 text-[11.5px] text-[#6E5C48]">
                      反事实预览：若撤去「前提 A」或「前提 B」，本条推演即自动失效
                    </div>

                    <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                      <div className="flex flex-wrap items-center gap-3 text-[12px] text-[#3B2E24]">
                        <label className="inline-flex items-center gap-1.5 cursor-pointer">
                          <GrimoireCheckbox
                            checked={worldRuleDraft.enabled}
                            ariaLabel="启用该世界规律"
                            onChange={(checked) =>
                              setWorldRuleDraft((d) => (d ? { ...d, enabled: checked } : d))
                            }
                          />
                          <span>启用</span>
                        </label>
                        <label className="inline-flex items-center gap-1.5 cursor-pointer">
                          <GrimoireCheckbox
                            checked={worldRuleDraft.approvedByDirector}
                            ariaLabel="导演已确认"
                            onChange={(checked) =>
                              setWorldRuleDraft((d) =>
                                d ? { ...d, approvedByDirector: checked } : d,
                              )
                            }
                          />
                          <span>导演已确认</span>
                        </label>
                      </div>

                      <div className="flex items-center gap-1.5">
                        <GrimoireButton
                          variant="parchment"
                          size="sm"
                          disabled={worldRulesSaving}
                          onClick={() => {
                            setWorldRuleDraft(null);
                            setEditingWorldRuleId(null);
                            setWorldRuleFormError(null);
                          }}
                        >
                          取消
                        </GrimoireButton>
                        <GrimoireButton
                          variant="seal"
                          size="sm"
                          disabled={worldRulesSaving}
                          onClick={() => void handleSaveWorldRuleDraft()}
                        >
                          {worldRulesSaving ? "保存中…" : "保存规律"}
                        </GrimoireButton>
                      </div>
                    </div>
                  </div>
                )}

                {/* Rules List */}
                {worldRules.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-[#D4C09B] bg-[#FBF6EA] px-3 py-4 text-center text-[12px] text-[#6E5C48]">
                    当前角色卡尚无导演确认的世界规律（最多 8 条）。点击右上角「新增规律」添加两条独立前提构成的受控推演。
                  </div>
                ) : (
                  <div className="space-y-2.5">
                    {worldRules.map((rule) => (
                      <article
                        key={rule.id}
                        data-testid="director-world-rule-card"
                        className={`rounded-lg border border-[#D4C09B] bg-[#FBF6EA] p-2.5 space-y-2 text-[12px] ${
                          rule.enabled ? "" : "opacity-65"
                        }`}
                      >
                        <div className="flex flex-wrap items-center justify-between gap-1.5">
                          <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                            <span className="font-semibold text-[12.5px] text-[#2F231D] truncate">
                              {rule.title}
                            </span>
                            <span className="grimoire-stamp indigo !py-0.5 !px-1.5 !text-[10.5px]">
                              {rule.scope.audience === "restricted" ? "受限" : "公开"}
                            </span>
                            {rule.approvedByDirector ? (
                              <span className="grimoire-stamp !py-0.5 !px-1.5 !text-[10.5px]">
                                导演已确认
                              </span>
                            ) : (
                              <span className="grimoire-stamp brass !py-0.5 !px-1.5 !text-[10.5px]">
                                待确认
                              </span>
                            )}
                            {rule.cardRevision && (
                              <span className="font-mono text-[10.5px] text-[#7D6A50]">
                                rev:{rule.cardRevision}
                              </span>
                            )}
                          </div>
                          {(rule.scope.place || rule.scope.era) && (
                            <span className="text-[11px] text-[#7D6A50]">
                              {[rule.scope.place, rule.scope.era].filter(Boolean).join(" · ")}
                            </span>
                          )}
                        </div>

                        <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                          <div className="rounded border border-[#E4D3B3] bg-[#FFFDF8] p-2 space-y-0.5">
                            <div className="flex items-center justify-between gap-1 text-[11px]">
                              <span className="font-semibold text-[#38487E]">前提 A</span>
                              <span className="truncate font-mono text-[#7D6A50]">
                                {rule.premiseA.sourceId}
                              </span>
                            </div>
                            <div className="text-[12px] leading-snug text-[#2F231D]">
                              {rule.premiseA.text}
                            </div>
                          </div>

                          <div className="rounded border border-[#E4D3B3] bg-[#FFFDF8] p-2 space-y-0.5">
                            <div className="flex items-center justify-between gap-1 text-[11px]">
                              <span className="font-semibold text-[#7A541C]">前提 B</span>
                              <span className="truncate font-mono text-[#7D6A50]">
                                {rule.premiseB.sourceId}
                              </span>
                            </div>
                            <div className="text-[12px] leading-snug text-[#2F231D]">
                              {rule.premiseB.text}
                            </div>
                          </div>
                        </div>

                        <div className="rounded border border-[#4F6D52]/35 bg-[#FFFDF8] p-2 space-y-1">
                          <div className="flex items-center justify-between gap-2 text-[11px]">
                            <span className="font-semibold text-[#3B5940]">最弱具体后果</span>
                            <span className="font-mono text-[#7D6A50]">
                              {countUnicodeScalars(rule.weakestConsequence)} 字
                            </span>
                          </div>
                          <div className="font-serif text-[12.5px] leading-relaxed text-[#2F231D]">
                            {rule.weakestConsequence}
                          </div>
                        </div>

                        {rule.triggers.length > 0 && (
                          <div className="flex flex-wrap items-center gap-1 text-[11px] text-[#5D4A35]">
                            <span className="font-medium">触发词：</span>
                            {rule.triggers.map((t, idx) => (
                              <span
                                key={`${rule.id}-tr-${idx}`}
                                className="rounded border border-[#D4C09B] bg-[#FFFDF8] px-1.5 py-0.5"
                              >
                                {t}
                              </span>
                            ))}
                          </div>
                        )}

                        <div className="text-[11.5px] text-[#7A2A34]">
                          <span className="font-medium">作废反证：</span>
                          <span>
                            {rule.invalidatingEvidence.length > 0
                              ? rule.invalidatingEvidence.join("；")
                              : "无（仅随前提撤销失效）"}
                          </span>
                        </div>

                        <div className="rounded border border-dashed border-[#C5A265] bg-[#FFFDF8] px-2 py-1 text-[11px] text-[#6E5C48]">
                          若撤去「前提 A」或「前提 B」，本条推演即自动失效
                        </div>

                        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E4D3B3] pt-2 text-[11.5px]">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <button
                              type="button"
                              disabled={worldRulesSaving}
                              onClick={() => void handleToggleWorldRuleField(rule.id, "enabled")}
                              className={`rounded-full border px-2 py-0.5 transition-colors cursor-pointer disabled:opacity-50 ${
                                rule.enabled
                                  ? "border-[#38487E] bg-[#EEF1F8] font-medium text-[#38487E]"
                                  : "border-[#D4C09B] bg-[#FFFDF8] text-[#6E5C48]"
                              }`}
                            >
                              {rule.enabled ? "已启用" : "已停用"}
                            </button>
                            <button
                              type="button"
                              disabled={worldRulesSaving}
                              onClick={() =>
                                void handleToggleWorldRuleField(rule.id, "approvedByDirector")
                              }
                              className={`rounded-full border px-2 py-0.5 transition-colors cursor-pointer disabled:opacity-50 ${
                                rule.approvedByDirector
                                  ? "border-[#9E3B49] bg-[#F8E7E2] font-medium text-[#7A2A34]"
                                  : "border-[#D4C09B] bg-[#FFFDF8] text-[#6E5C48]"
                              }`}
                            >
                              {rule.approvedByDirector ? "取消确认" : "确认生效"}
                            </button>
                          </div>

                          <div className="flex items-center gap-1.5">
                            <button
                              type="button"
                              disabled={worldRulesSaving}
                              onClick={() => handleOpenEditWorldRule(rule)}
                              className="inline-flex items-center gap-1 rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2 py-0.5 font-medium text-[#5D4A35] hover:border-[#38487E] hover:text-[#38487E] disabled:opacity-50 cursor-pointer"
                            >
                              <PencilIcon className="h-3 w-3" />
                              <span>编辑</span>
                            </button>
                            <button
                              type="button"
                              disabled={worldRulesSaving}
                              onClick={() => void handleDeleteWorldRule(rule)}
                              className="inline-flex items-center gap-1 rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2 py-0.5 font-medium text-[#9E3B49] hover:border-[#9E3B49] hover:bg-[#F8E7E2] disabled:opacity-50 cursor-pointer"
                            >
                              <Trash2Icon className="h-3 w-3" />
                              <span>删除</span>
                            </button>
                          </div>
                        </div>
                      </article>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
    </>
  );
};
