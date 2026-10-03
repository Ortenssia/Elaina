import { useEffect, useRef, useState } from "react";
import type { ModelChoiceGroup } from "../Service/settings/modelRoutePolicy";
import type { StardustChatWorkspaceSettings as Workspace } from "../Service/stardustWorkspaceTypes";
import StardustModelSetPicker from "./StardustModelSetPicker";
import StardustSelect from "./StardustSelect";

const field = "w-full min-w-0 rounded-lg border border-white/10 bg-black/30 px-3 py-2 text-sm outline-none focus:border-violet-400/50";
const button = "rounded-lg border border-white/15 px-3 py-2 text-xs hover:bg-white/10 disabled:opacity-40";
export default function StardustChatWorkspaceSettings({ workspace, groups, busy, onSave, onCreate, onRemove, onBusyChange }: {
  workspace: Workspace; groups: ModelChoiceGroup[]; busy: boolean;
  onSave: (draft: Workspace) => Promise<boolean>; onCreate: (draft: Workspace) => Promise<boolean>; onRemove: () => Promise<boolean>;
  onBusyChange?: (busy: boolean) => void;
}) {
  const [draft, setDraft] = useState(() => structuredClone(workspace));
  const [remove, setRemove] = useState(false), [message, setMessage] = useState("");
  const [picking, setPicking] = useState(false), pickLock = useRef(false);
  const mounted = useRef(true), generation = useRef(0), owner = useRef(workspace);
  owner.current = workspace;
  useEffect(() => { mounted.current = true; ++generation.current; pickLock.current = false; setPicking(false); return () => { mounted.current = false; ++generation.current; }; }, []);
  useEffect(() => { setDraft(structuredClone(workspace)); setRemove(false); }, [workspace.id, workspace.revision]);
  const display = <K extends keyof Workspace["display"]>(key: K, value: Workspace["display"][K]) => setDraft((previous) => ({ ...previous, display: { ...previous.display, [key]: value } }));
  const chooseDirectory = async () => {
    if (pickLock.current || busy) return;
    pickLock.current = true; setPicking(true); onBusyChange?.(true);
    const life = generation.current, id = workspace.id, revision = workspace.revision;
    try {
      const { commandBus } = await import("../Service/commandBus");
      const path = await commandBus.pickStardustOutputDirectory(draft.outputDirectory ?? undefined);
      if (!mounted.current || life !== generation.current || owner.current.id !== id || owner.current.revision !== revision) return;
      if (path !== null) setDraft((previous) => ({ ...previous, outputDirectory: path }));
      setMessage(path === null ? "已取消选择文件夹。" : "保存设置后，导出时将从这个目录开始。");
    } catch (error) { if (mounted.current && life === generation.current) setMessage(String(error)); }
    finally { if (mounted.current && life === generation.current) { pickLock.current = false; setPicking(false); onBusyChange?.(false); } }
  };
  return <details data-stardust-chat-settings className="border-b border-white/10 bg-violet-950/10 px-5 py-3">
    <summary className="cursor-pointer text-xs text-violet-200">聊天区设置 · {workspace.name}</summary>
    <fieldset disabled={busy || picking} className="mt-4 space-y-5 text-zinc-300">
      <label className="block space-y-1 text-xs">聊天区名称<input aria-label="聊天区名称" maxLength={80} value={draft.name} onChange={(event) => setDraft({ ...draft, name: event.target.value })} className={field} /></label>
      <div className="space-y-2"><p className="text-xs text-zinc-400">新对话的默认模型</p><StardustModelSetPicker name="stardust-workspace-default-model" groups={groups} models={draft.settings.models} disabled={busy} onChange={(models) => setDraft({ ...draft, settings: { ...draft.settings, models } })} /></div>
      <label className="block space-y-1 text-xs">新对话的系统提示词<textarea aria-label="聊天区系统提示词" rows={3} maxLength={12000} value={draft.settings.systemPrompt} onChange={(event) => setDraft({ ...draft, settings: { ...draft.settings, systemPrompt: event.target.value } })} className={field} /></label>
      <label className="block max-w-xs space-y-1 text-xs">上下文消息上限<input aria-label="聊天上下文消息上限" type="number" min={2} max={200} value={draft.settings.maxContextMessages} onChange={(event) => setDraft({ ...draft, settings: { ...draft.settings, maxContextMessages: Number(event.target.value) } })} className={field} /></label>
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
        <div className="space-y-1 text-xs"><span className="block text-zinc-400">内容格式</span><StardustSelect aria-label="聊天内容格式" value={draft.display.renderMode} onChange={(val) => display("renderMode", val as "markdown" | "plain")} className="w-full" options={[{ value: "markdown", label: "Markdown" }, { value: "plain", label: "纯文本" }]} /></div>
        <label className="space-y-1 text-xs">字体大小<input aria-label="聊天字体大小" type="number" min={12} max={24} value={draft.display.fontSize} onChange={(event) => display("fontSize", Number(event.target.value))} className={field} /></label>
        <div className="space-y-1 text-xs"><span className="block text-zinc-400">字体</span><StardustSelect aria-label="聊天字体" value={draft.display.fontFamily} onChange={(val) => display("fontFamily", val as Workspace["display"]["fontFamily"])} className="w-full" options={[{ value: "system", label: "系统字体" }, { value: "serif", label: "衬线字体" }, { value: "mono", label: "等宽字体" }]} /></div>
        <label className="space-y-1 text-xs">行距<input aria-label="聊天行距" type="number" min={1.3} max={2.2} step={0.1} value={draft.display.lineHeight} onChange={(event) => display("lineHeight", Number(event.target.value))} className={field} /></label>
        <div className="space-y-1 text-xs"><span className="block text-zinc-400">内容宽度</span><StardustSelect aria-label="聊天内容宽度" value={draft.display.contentWidth} onChange={(val) => display("contentWidth", val as Workspace["display"]["contentWidth"])} className="w-full" options={[{ value: "comfortable", label: "舒适阅读" }, { value: "wide", label: "宽屏" }, { value: "full", label: "填满聊天区" }]} /></div>
      </div>
      <div className="flex flex-wrap gap-4 text-xs">{([['mathEnabled', '数学公式'], ['codeHighlight', '代码高亮'], ['codeWrap', '代码自动换行'], ['codeLineNumbers', '代码行号']] as const).map(([key, label]) => <label key={key} className="flex items-center gap-2"><input aria-label={label} type="checkbox" checked={draft.display[key]} onChange={(event) => display(key, event.target.checked)} />{label}</label>)}</div>
      <label className="block space-y-1 text-xs">导出目录（可选）<div className="flex gap-2"><input aria-label="聊天导出目录" value={draft.outputDirectory ?? ""} onChange={(event) => setDraft({ ...draft, outputDirectory: event.target.value || null })} placeholder="每次导出时选择位置" className={field} /><button type="button" onClick={() => void chooseDirectory()} className={`${button} shrink-0`}>选择文件夹</button></div></label>
      <p className="text-xs leading-6 text-zinc-500">显示设置应用于这个聊天区。模型、提示词与上下文默认值用于新对话；已有对话保留创建时的设置。导出时仍可选择文件名和位置。</p>
      {message && <p role="status" className="text-xs text-violet-200">{message}</p>}
      <div className="flex flex-wrap gap-2"><button type="button" disabled={!draft.name.trim()} onClick={() => void onSave(draft)} className={`${button} bg-violet-500/15`}>保存聊天区设置</button><button type="button" disabled={!draft.name.trim()} onClick={() => void onCreate({ ...draft, name: draft.name === workspace.name ? `${draft.name} 副本` : draft.name })} className={button}>新建聊天区</button>{workspace.id !== "default" && <button type="button" onClick={() => setRemove(true)} className={button}>移除聊天区</button>}</div>
      {remove && <div role="alert" className="space-y-2 text-xs text-amber-200"><p>移除这个聊天区？已有对话会保留在默认聊天区。</p><button type="button" onClick={() => void onRemove()} className={button}>确认移除聊天区</button><button type="button" onClick={() => setRemove(false)} className={`${button} ml-2`}>保留聊天区</button></div>}
    </fieldset>
  </details>;
}
