import { useRef, useState } from "react";
import { commandBus } from "../Service/commandBus";
import { MANAGED_WINDOWS } from "../Service/managedWindows";
import { quickAskConfigError } from "../Service/quickAskTypes";
import type { StardustQuickAskConfig } from "../Service/tts";
import { useStardustAssistants } from "../Service/useStardustAssistants";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Select } from "./ui/select";

export default function StardustQuickAskSettings({ config, disabled, onChange }: {
  config: StardustQuickAskConfig; disabled: boolean; onChange: (config: StardustQuickAskConfig) => void;
}) {
  const assistants = useStardustAssistants();
  const [opening, setOpening] = useState(false), [message, setMessage] = useState("");
  const openLock = useRef(false);
  const selected = assistants.catalog?.assistants.some((assistant) => assistant.id === config.assistantId);
  const validation = quickAskConfigError(config);
  const open = async () => {
    if (openLock.current) return;
    openLock.current = true; setOpening(true); setMessage("");
    try { await commandBus.openWindow(MANAGED_WINDOWS.quick_ask); }
    catch (error) { setMessage(`快速提问窗口打开失败：${String(error)}`); }
    finally { openLock.current = false; setOpening(false); }
  };
  return <section data-stardust-quick-ask-settings className="rounded-3xl border border-violet-300/15 bg-gradient-to-br from-violet-950/25 via-[#160c2b]/50 to-[#0e071c]/80 p-6 shadow-sm">
    <div className="flex flex-wrap items-center justify-between gap-3"><h3 className="font-serif text-base font-semibold text-zinc-100">快速提问</h3>
      <Button disabled={disabled || opening} onClick={() => void open()}>{opening ? "正在打开…" : "打开快速提问"}</Button>
    </div>
    <p className="mt-1.5 text-xs leading-6 text-zinc-400">随时唤起一个小窗口提问，每个问题单独保存为话题。此处选择的助手只影响快速提问。</p>
    <fieldset disabled={disabled} className="mt-4 grid min-w-0 gap-4 md:grid-cols-2">
      <label className="space-y-1.5"><span className="text-xs text-zinc-300">唤起快捷键</span><Input aria-label="快速提问快捷键" value={config.shortcut} placeholder="Ctrl+Shift+Space" onChange={(event) => onChange({ ...config, shortcut: event.target.value })} /></label>
      <div className="space-y-1.5"><span className="text-xs text-zinc-300">提问助手</span><Select aria-label="快速提问助手" value={config.assistantId} disabled={disabled || !assistants.catalog}
        options={[{ value: "", label: "请选择助手" }, ...(config.assistantId && !selected ? [{ value: config.assistantId, label: `${config.assistantId}（不可用）`, disabled: true }] : []), ...(assistants.catalog?.assistants.map((assistant) => ({ value: assistant.id, label: assistant.name })) ?? [])]}
        onChange={(assistantId) => onChange({ ...config, assistantId })} className="w-full" /></div>
    </fieldset>
    <div className="mt-3 flex flex-wrap items-center gap-3"><Button size="sm" disabled={disabled} onClick={() => void assistants.reread()}>刷新助手列表</Button><p className="text-xs text-zinc-500">随「保存全部默认设置」保存。快捷键冲突时，仍可用上方按钮打开窗口。</p></div>
    {(!config.assistantId || (assistants.catalog && !selected)) && <p className="mt-2 text-xs text-amber-200">请先选择可用助手，并为它设置聊天模型。</p>}
    {(validation || assistants.message || message) && <p role="status" className="mt-2 text-xs leading-6 text-rose-300">{validation || assistants.message || message}</p>}
  </section>;
}
