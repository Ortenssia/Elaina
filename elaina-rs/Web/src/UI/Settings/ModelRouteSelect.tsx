import React from "react";
import { normalizeTtsProvider, type ModelRoute } from "../../Service/tts";
import type { ModelChoiceGroup } from "../../Service/settings/modelRoutePolicy";

export const modelChoiceValue = (provider: string, model: string) => JSON.stringify([provider, model]);

interface ModelRouteSelectProps {
  name: string;
  route: ModelRoute;
  groups: ModelChoiceGroup[];
  optional?: boolean;
  /** Label and hint for the empty choice of an optional route. */
  emptyLabel?: string;
  emptyHint?: string;
  disabled?: boolean;
  className?: string;
  localWeights?: boolean;
  onChange: (route: Pick<ModelRoute, "provider" | "model">) => void;
}

// Encode both fields so identical model IDs at different providers stay distinct.
export const ModelRouteSelect: React.FC<ModelRouteSelectProps> = ({
  name, route, groups, optional = false, emptyLabel = "不启用",
  emptyHint = "保存后不再使用此功能；选择模型可重新启用。",
  disabled, className, localWeights = false, onChange,
}) => {
  if (localWeights) {
    const providers = [...new Map(groups.map((group) => [normalizeTtsProvider(group.provider), group])).values()];
    const current = normalizeTtsProvider(route.provider);
    return <label className="col-span-full block min-w-0">
      <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">模型大类</span>
      <select name={name} value={current} disabled={disabled} className={className} onChange={(event) => {
        const group = providers.find((item) => normalizeTtsProvider(item.provider) === event.target.value);
        if (group) onChange({ provider: group.provider, model: normalizeTtsProvider(group.provider) === current ? route.model : (group.models[0]?.id ?? "default") });
      }}>
        <option value="" disabled>请选择语音引擎</option>
        {current && !providers.some((group) => normalizeTtsProvider(group.provider) === current) && <option value={current}>{route.provider}（当前引擎）</option>}
        {providers.map((group) => <option key={group.provider} value={normalizeTtsProvider(group.provider)}>{normalizeTtsProvider(group.provider)}</option>)}
      </select>
    </label>;
  }
  const bound = Boolean(route.provider.trim() && route.model.trim());
  const selected = groups.find((group) => group.provider === route.provider)
    ?.models.find((model) => model.id === route.model);
  const value = bound ? modelChoiceValue(route.provider, route.model) : "";
  const visibleGroups = bound && !groups.some((group) => group.provider === route.provider)
    ? [{ provider: route.provider, models: [] }, ...groups] : groups;
  return (
    <label className="col-span-full block min-w-0">
      <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">模型</span>
      <select
        name={name}
        value={value}
        disabled={disabled}
        className={className}
        onChange={(event) => {
          if (event.target.value === "" && optional) {
            onChange({ provider: "", model: "" });
            return;
          }
          for (const group of groups) {
            const model = group.models.find((candidate) => modelChoiceValue(group.provider, candidate.id) === event.target.value);
            if (model) { onChange({ provider: group.provider, model: model.id }); return; }
          }
        }}
      >
        <option value="" disabled={!optional}>{optional ? emptyLabel : "请选择模型"}</option>
        {visibleGroups.map((group) => (
          <optgroup key={group.provider} label={group.provider}>
            {bound && !selected && group.provider === route.provider && (
              <option value={value} disabled>
                {route.model} · {route.provider}（{localWeights ? "当前权重组合" : "当前绑定，未在列表中"}）
              </option>
            )}
            {group.models.length ? group.models.map((model) => (
              <option key={model.id} value={modelChoiceValue(group.provider, model.id)}>
                {model.id} · {group.provider}{model.warning ? `（${model.warning}）` : ""}
              </option>
            )) : <option disabled value={`empty:${group.provider}`}>暂无模型，请先刷新或添加模型</option>}
          </optgroup>
        ))}
      </select>
      {!bound && optional ? (
        <span className="mt-1 block text-[10px] text-[var(--elaina-text-muted)]">{emptyHint}</span>
      ) : bound && !selected && !localWeights ? (
        <span className="mt-1 block text-[10px] text-amber-200/85">当前绑定已保留，但当前接口列表中没有此模型。请刷新列表、重新选择，或在连接设置中添加手动模型。</span>
      ) : selected?.warning ? (
        <span className="mt-1 block text-[10px] text-amber-200/85">⚠ {selected.warning}，请确认模型能力。</span>
      ) : null}
    </label>
  );
};
