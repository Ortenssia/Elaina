import React, { useState, useRef, useEffect } from "react";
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

const ModelRouteSelectMenu: React.FC<{
  displayLabel: string;
  buttonClass: string;
  disabled?: boolean;
  optional?: boolean;
  emptyLabel?: string;
  bound?: boolean;
  selected?: any;
  route: ModelRoute;
  localWeights?: boolean;
  providers?: ModelChoiceGroup[];
  current?: string;
  visibleGroups?: ModelChoiceGroup[];
  onChange: (route: Pick<ModelRoute, "provider" | "model">) => void;
}> = ({
  displayLabel,
  buttonClass,
  disabled,
  optional,
  emptyLabel,
  bound,
  selected,
  route,
  localWeights,
  providers,
  current,
  visibleGroups,
  onChange,
}) => {
  const [isOpen, setIsOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    const handlePointerDown = (event: PointerEvent) => {
      if (containerRef.current && !containerRef.current.contains(event.target as Node)) {
        setIsOpen(false);
      }
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setIsOpen(false);
      }
    };
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [isOpen]);

  if (localWeights && providers) {
    return (
      <div ref={containerRef} className="relative w-full">
        <button
          type="button"
          disabled={disabled}
          onClick={() => setIsOpen((prev) => !prev)}
          className={buttonClass}
        >
          <span className="truncate">{current || "请选择语音引擎"}</span>
          <span className={`shrink-0 text-[10px] text-violet-300/70 transition-transform duration-200 ${isOpen ? "rotate-180" : ""}`}>▾</span>
        </button>
        {isOpen && (
          <div role="listbox" className="absolute left-0 top-full z-50 mt-1.5 min-w-full w-max max-h-60 overflow-y-auto space-y-1 rounded-2xl border border-violet-300/25 bg-[#140b24]/95 p-1.5 shadow-[0_16px_36px_rgba(0,0,0,0.85),0_0_20px_rgba(124,58,237,0.25)] backdrop-blur-2xl">
            {providers.map((group) => {
              const prov = normalizeTtsProvider(group.provider);
              const isSelected = prov === current;
              return (
                <button
                  key={prov}
                  type="button"
                  disabled={disabled}
                  onClick={() => {
                    onChange({
                      provider: group.provider,
                      model: prov === current ? route.model : (group.models[0]?.id ?? "default"),
                    });
                    setIsOpen(false);
                  }}
                  className={`flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-1.5 text-left text-xs transition-all ${
                    isSelected
                      ? "bg-violet-600/30 font-semibold text-white border border-violet-400/30 shadow-[0_0_8px_rgba(168,85,247,0.2)]"
                      : "text-zinc-300 hover:bg-white/10 hover:text-white"
                  }`}
                >
                  <span className="truncate">{prov}</span>
                  {isSelected && <span className="text-[10px] text-amber-300">✦</span>}
                </button>
              );
            })}
          </div>
        )}
      </div>
    );
  }

  return (
    <div ref={containerRef} className="relative w-full">
      <button
        type="button"
        disabled={disabled}
        onClick={() => setIsOpen((prev) => !prev)}
        className={buttonClass}
      >
        <span className="truncate">{displayLabel}</span>
        <span className={`shrink-0 text-[10px] text-violet-300/70 transition-transform duration-200 ${isOpen ? "rotate-180" : ""}`}>▾</span>
      </button>
      {isOpen && (
        <div role="listbox" className="absolute left-0 top-full z-50 mt-1.5 min-w-full w-max max-h-64 overflow-y-auto space-y-1.5 rounded-2xl border border-violet-300/25 bg-[#140b24]/95 p-2 shadow-[0_16px_36px_rgba(0,0,0,0.85),0_0_20px_rgba(124,58,237,0.25)] backdrop-blur-2xl">
          {optional && (
            <button
              type="button"
              disabled={disabled}
              onClick={() => {
                onChange({ provider: "", model: "" });
                setIsOpen(false);
              }}
              className={`flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-1.5 text-left text-xs transition-all ${
                !bound
                  ? "bg-violet-600/30 font-semibold text-white border border-violet-400/30 shadow-[0_0_8px_rgba(168,85,247,0.2)]"
                  : "text-zinc-400 hover:bg-white/10 hover:text-white"
              }`}
            >
              <span className="truncate">{emptyLabel}</span>
              {!bound && <span className="text-[10px] text-amber-300">✦</span>}
            </button>
          )}
          {visibleGroups?.map((group) => (
            <div key={group.provider} className="space-y-1">
              <div className="px-2.5 pt-1.5 pb-0.5 text-[10px] font-bold tracking-wider text-amber-300/70 uppercase">
                {group.provider}
              </div>
              {bound && !selected && group.provider === route.provider && (
                <div className="rounded-xl border border-amber-400/20 bg-amber-500/10 px-3 py-1.5 text-xs text-amber-200">
                  {route.model} · {route.provider}（当前绑定，未在列表中）
                </div>
              )}
              {group.models.length ? (
                group.models.map((model) => {
                  const isSelected = bound && group.provider === route.provider && model.id === route.model;
                  return (
                    <button
                      key={model.id}
                      type="button"
                      disabled={disabled}
                      onClick={() => {
                        onChange({ provider: group.provider, model: model.id });
                        setIsOpen(false);
                      }}
                      className={`flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-1.5 text-left text-xs transition-all ${
                        isSelected
                          ? "bg-violet-600/30 font-semibold text-white border border-violet-400/30 shadow-[0_0_8px_rgba(168,85,247,0.2)]"
                          : "text-zinc-300 hover:bg-white/10 hover:text-white"
                      }`}
                    >
                      <span className="truncate">
                        {model.id} {model.warning ? `（${model.warning}）` : ""}
                      </span>
                      {isSelected && <span className="text-[10px] text-amber-300">✦</span>}
                    </button>
                  );
                })
              ) : (
                <div className="px-3 py-1 text-xs italic text-zinc-500">
                  此连接暂无可选择的模型
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
};

// Encode both fields so identical model IDs at different providers stay distinct.
export const ModelRouteSelect: React.FC<ModelRouteSelectProps> = ({
  name, route, groups, optional = false, emptyLabel = "不启用",
  emptyHint = "保存后不再使用此功能；选择模型可重新启用。",
  disabled, className, localWeights = false, onChange,
}) => {
  const buttonClass = className
    ? `${className} flex items-center justify-between gap-2 cursor-pointer`
    : "flex w-full items-center justify-between gap-2 rounded-xl border border-violet-300/20 bg-[#160b2b]/90 px-3 py-2 text-xs font-medium text-violet-200 shadow-inner backdrop-blur-md transition-all hover:border-violet-300/40 hover:bg-[#1a0e33] focus:border-violet-400 focus:outline-none disabled:cursor-not-allowed disabled:opacity-35";

  if (localWeights) {
    const providers = [...new Map(groups.map((group) => [normalizeTtsProvider(group.provider), group])).values()];
    const current = normalizeTtsProvider(route.provider);
    return (
      <label className="col-span-full block min-w-0 relative">
        <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">模型大类</span>
        <select
          name={name}
          value={current}
          disabled={disabled}
          className="sr-only absolute h-0 w-0 pointer-events-none opacity-0"
          tabIndex={-1}
          aria-hidden="true"
          onChange={(event) => {
            const group = providers.find((item) => normalizeTtsProvider(item.provider) === event.target.value);
            if (group) onChange({ provider: group.provider, model: normalizeTtsProvider(group.provider) === current ? route.model : (group.models[0]?.id ?? "default") });
          }}
        >
          <option value="" disabled>请选择语音引擎</option>
          {current && !providers.some((group) => normalizeTtsProvider(group.provider) === current) && <option value={current}>{route.provider}（当前引擎）</option>}
          {providers.map((group) => <option key={group.provider} value={normalizeTtsProvider(group.provider)}>{normalizeTtsProvider(group.provider)}</option>)}
        </select>
        <ModelRouteSelectMenu
          displayLabel={current || "请选择语音引擎"}
          buttonClass={buttonClass}
          disabled={disabled}
          localWeights={true}
          providers={providers}
          current={current}
          route={route}
          onChange={onChange}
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

  let displayLabel = optional ? emptyLabel : "请选择模型";
  if (bound) {
    if (selected) {
      displayLabel = `${selected.id} · ${route.provider}`;
    } else {
      displayLabel = `${route.model} · ${route.provider}（当前绑定，未在列表中）`;
    }
  }

  return (
    <label className="col-span-full block min-w-0 relative">
      <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">模型</span>
      <select
        name={name}
        value={value}
        disabled={disabled}
        className="sr-only absolute h-0 w-0 pointer-events-none opacity-0"
        tabIndex={-1}
        aria-hidden="true"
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
      <ModelRouteSelectMenu
        displayLabel={displayLabel}
        buttonClass={buttonClass}
        disabled={disabled}
        optional={optional}
        emptyLabel={emptyLabel}
        bound={bound}
        selected={selected}
        route={route}
        visibleGroups={visibleGroups}
        onChange={onChange}
      />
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

