import type { ModelRoute } from "../Service/tts";
import type { ModelChoiceGroup } from "../Service/settings/modelRoutePolicy";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";

const control = "rounded-lg border border-white/10 bg-black/25 px-3 py-2 text-xs text-zinc-200 outline-none focus:border-violet-300/40 disabled:opacity-40";

export default function StardustModelSetPicker({ models, groups, name, disabled = false, onChange }: {
  models: ModelRoute[];
  groups: ModelChoiceGroup[];
  name: string;
  disabled?: boolean;
  onChange: (models: ModelRoute[]) => void;
}) {
  return <div className="space-y-2" data-stardust-model-set={name}>
    {models.map((route, index) => <div key={index} className="flex min-w-0 items-start gap-2">
      <div className="min-w-0 flex-1"><ModelRouteSelect name={`${name}-${index}`} route={route} groups={groups} disabled={disabled} className={`${control} w-full`}
        onChange={(choice) => onChange(models.map((current, item) => item === index ? { ...current, ...choice } : current))} /></div>
      <button type="button" disabled={disabled} aria-label={`移除模型 ${index + 1}`} onClick={() => onChange(models.filter((_, item) => item !== index))} className={`${control} mt-5`}>×</button>
    </div>)}
    <div className="flex flex-wrap items-center gap-3">
      <button type="button" disabled={disabled || models.length >= 4} onClick={() => onChange([...models, { provider: "", model: "" }])} className={control}>添加模型</button>
      <span className="text-[10px] leading-5 text-zinc-500">选择 1–4 个模型。各模型独立回答；继续对话时选择一个已完成的回答。</span>
    </div>
  </div>;
}
