import type React from "react";
import { normalizeTtsProvider, type ModelRoute } from "../../Service/tts";
import type { ModelChoiceGroup } from "../../Service/settings/modelRoutePolicy";
import { Select, type SelectGroup, type SelectOption } from "../ui/select";
import { TheaterVendorLogo } from "../Theater/TheaterVendorLogo";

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

const caption = "mb-1 block text-[10.5px] font-semibold tracking-[0.08em] text-[#7D6340]";

// Encode both fields so identical model IDs at different providers stay distinct.
export const ModelRouteSelect: React.FC<ModelRouteSelectProps> = ({
  name, route, groups, optional = false, emptyLabel = "不启用",
  emptyHint = "保存后不再使用此功能；选择模型可重新启用。",
  disabled, className, localWeights = false, onChange,
}) => {
  if (localWeights) {
    const providers = [...new Map(groups.map((group) => [normalizeTtsProvider(group.provider), group])).values()];
    const current = normalizeTtsProvider(route.provider);
    const options: SelectOption[] = [
      ...(current && !providers.some((group) => normalizeTtsProvider(group.provider) === current)
        ? [{ value: current, label: `${route.provider}（当前引擎）` }] : []),
      ...providers.map((group) => ({ value: normalizeTtsProvider(group.provider), label: normalizeTtsProvider(group.provider) })),
    ];
    return (
      <label className="col-span-full block min-w-0">
        <span className={caption}>模型大类</span>
        <Select
          name={name}
          value={current}
          options={options}
          placeholder="请选择语音引擎"
          disabled={disabled}
          className={className}
          onChange={(next) => {
            const group = providers.find((item) => normalizeTtsProvider(item.provider) === next);
            if (group) onChange({ provider: group.provider, model: normalizeTtsProvider(group.provider) === current ? route.model : (group.models[0]?.id ?? "default") });
          }}
        />
      </label>
    );
  }

  const bound = Boolean(route.provider.trim() && route.model.trim());
  const selected = groups.find((group) => group.provider === route.provider)
    ?.models.find((model) => model.id === route.model);
  const value = bound ? modelChoiceValue(route.provider, route.model) : "";
  const visibleGroups = bound && !groups.some((group) => group.provider === route.provider)
    ? [{ provider: route.provider, models: [] }, ...groups] : groups;
  const selectGroups: SelectGroup[] = visibleGroups.map((group) => ({
    label: group.provider,
    emptyLabel: "暂无模型，请先刷新或添加模型",
    options: [
      ...(bound && !selected && group.provider === route.provider
        ? [
            {
              value,
              label: (
                <span className="inline-flex min-w-0 items-center gap-1.5">
                  <TheaterVendorLogo
                    provider={route.provider}
                    model={route.model}
                    className="h-3.5 w-3.5 shrink-0 opacity-80"
                  />
                  <span className="truncate">
                    {`${route.model} · ${route.provider}（当前绑定，未在列表中）`}
                  </span>
                </span>
              ),
              disabled: true,
            },
          ]
        : []),
      ...group.models.map((model) => ({
        value: modelChoiceValue(group.provider, model.id),
        label: (
          <span className="inline-flex min-w-0 items-center gap-1.5">
            <TheaterVendorLogo
              provider={group.provider}
              model={model.id}
              className="h-3.5 w-3.5 shrink-0 opacity-85"
            />
            <span className="truncate">{model.id}</span>
            <span className="shrink-0 opacity-65">· {group.provider}</span>
            {model.warning ? (
              <span className="shrink-0 text-[#9E5B24]">（{model.warning}）</span>
            ) : null}
          </span>
        ),
      })),
    ],
  }));

  return (
    <label className="col-span-full block min-w-0">
      <span className={caption}>模型</span>
      <Select
        name={name}
        value={value}
        options={[{ value: "", label: optional ? emptyLabel : "请选择模型", disabled: !optional }]}
        groups={selectGroups}
        disabled={disabled}
        className={className}
        onChange={(next) => {
          if (next === "") {
            if (optional) onChange({ provider: "", model: "" });
            return;
          }
          for (const group of groups) {
            const model = group.models.find((candidate) => modelChoiceValue(group.provider, candidate.id) === next);
            if (model) { onChange({ provider: group.provider, model: model.id }); return; }
          }
        }}
      />
      {!bound && optional ? (
        <span className="mt-1 block text-[10px] text-[var(--elaina-text-muted)]">{emptyHint}</span>
      ) : bound && !selected ? (
        <span className="mt-1 block text-[10px] text-[#9E5B24]">当前绑定已保留，但当前接口列表中没有此模型。请刷新列表、重新选择，或在连接设置中添加手动模型。</span>
      ) : selected?.warning ? (
        <span className="mt-1 block text-[10px] text-[#9E5B24]">⚠ {selected.warning}，请确认模型能力。</span>
      ) : null}
    </label>
  );
};
