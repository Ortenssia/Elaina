import type {
  ConversationPromptPreset,
  ConversationPromptPresetsSettings,
} from "../Service/tts";

interface ConversationPromptSettingsProps {
  settings: ConversationPromptPresetsSettings;
  onChange: (settings: ConversationPromptPresetsSettings) => void;
  onMessage: (message: string) => void;
}

const inputClass =
  "w-full min-w-0 rounded-lg border border-white/10 bg-black/45 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-violet-300/40 focus:ring-2 focus:ring-violet-500/15";
const boundedText = (value: string, maximum: number) => Array.from(value).slice(0, maximum).join("");

export default function ConversationPromptSettings({
  settings,
  onChange,
  onMessage,
}: ConversationPromptSettingsProps) {
  const selected = settings.presets.find((preset) => preset.id === settings.selectedPresetId);
  const update = (patch: Partial<ConversationPromptPresetsSettings>) => {
    onChange({ ...settings, ...patch });
  };
  const updateSelected = (patch: Partial<ConversationPromptPreset>) => {
    if (!selected) return;
    update({ presets: settings.presets.map((preset) => preset.id === selected.id
      ? { ...preset, ...patch }
      : preset) });
  };
  const create = () => {
    if (settings.presets.length >= 16) {
      onMessage("最多保存 16 个提示词预设，请先删除一个。");
      return;
    }
    const preset: ConversationPromptPreset = {
      id: `prompt-${globalThis.crypto.randomUUID()}`,
      name: "新提示词预设",
      mainPrompt: "",
      postHistoryInstructions: "",
    };
    update({ presets: [...settings.presets, preset], selectedPresetId: preset.id });
    onMessage("已创建预设草稿；保存篇章设置后保留。启用开关保持原状态。");
  };
  const removeSelected = () => {
    if (!selected) return;
    update({
      presets: settings.presets.filter((preset) => preset.id !== selected.id),
      selectedPresetId: "",
      enabled: false,
    });
    onMessage("已删除所选预设草稿并关闭高级提示词；保存后生效。");
  };

  return (
    <details className="rounded-xl border border-white/8 bg-black/15 p-3">
      <summary className="cursor-pointer font-semibold text-violet-200/75">高级提示词（破甲）</summary>
      <div className="mt-3 space-y-3">
        <p className="text-[10px] leading-relaxed text-zinc-500">自定义创作指令只作用于 Stardust 对话；保存后下一轮生效。平台输出格式和工具权限仍由 Stardust 管理。</p>
        <label className="flex items-center gap-3 rounded-lg border border-white/10 px-3 py-2">
          <input
            type="checkbox"
            checked={settings.enabled}
            disabled={!selected && !settings.preferCharacterPrompts}
            onChange={(event) => update({ enabled: event.target.checked })}
          />
          <span>启用高级提示词</span>
        </label>
        <div className="flex flex-col gap-2 sm:flex-row sm:items-end">
          <label className="min-w-0 flex-1 space-y-1">
            <span>提示词预设</span>
            <select
              value={settings.selectedPresetId}
              className={inputClass}
              onChange={(event) => update({
                selectedPresetId: event.target.value,
                enabled: event.target.value || settings.preferCharacterPrompts ? settings.enabled : false,
              })}
            >
              <option value="">不使用预设</option>
              {settings.presets.map((preset) => <option key={preset.id} value={preset.id}>{preset.name || "未命名预设"}</option>)}
            </select>
          </label>
          <button type="button" onClick={create} disabled={settings.presets.length >= 16} className="rounded-lg border border-violet-300/20 px-3 py-2 text-violet-100 disabled:opacity-40">新建预设</button>
          <button type="button" onClick={removeSelected} disabled={!selected} className="rounded-lg border border-white/10 px-3 py-2 text-zinc-400 disabled:opacity-40">删除所选预设</button>
        </div>
        {selected ? (
          <div className="space-y-3 rounded-lg border border-white/6 bg-black/20 p-3">
            <label className="block space-y-1"><span>预设名称</span><input value={selected.name} onChange={(event) => updateSelected({ name: boundedText(event.target.value, 80) })} className={inputClass} /></label>
            <label className="block space-y-1"><span>主提示词／前置指令</span><textarea rows={5} value={selected.mainPrompt} onChange={(event) => updateSelected({ mainPrompt: boundedText(event.target.value, 6000) })} className={inputClass} /><span className="block text-[10px] text-zinc-500">放在角色与场景参考之前，最多 6000 字符。</span></label>
            <label className="block space-y-1"><span>历史后指令</span><textarea rows={5} value={selected.postHistoryInstructions} onChange={(event) => updateSelected({ postHistoryInstructions: boundedText(event.target.value, 6000) })} className={inputClass} /><span className="block text-[10px] text-zinc-500">放在本轮输入之后，最多 6000 字符。</span></label>
          </div>
        ) : <p className="text-[10px] text-zinc-500">新建一个预设，或开启下方的角色卡提示词选项后再启用。</p>}
        <label className="flex items-start gap-3 rounded-lg border border-white/10 px-3 py-2">
          <input
            type="checkbox"
            checked={settings.preferCharacterPrompts}
            onChange={(event) => update({
              preferCharacterPrompts: event.target.checked,
              enabled: event.target.checked || selected ? settings.enabled : false,
            })}
          />
          <span><span className="block">优先使用已单独确认的角色卡提示词</span><span className="mt-1 block text-[10px] leading-relaxed text-zinc-500">当前角色卡非空的主提示词或历史后指令替换预设对应项。导入和确认角色均不会自动确认提示词。</span></span>
        </label>
        <p className="text-[10px] leading-relaxed text-zinc-500">支持静态变量：{"{{char}}"} 为当前角色名（默认伊蕾娜），{"{{user}}"} 为“用户”；角色卡中的 {"{{original}}"} 为预设对应项。其余内容保留为文本，不执行脚本。</p>
      </div>
    </details>
  );
}
