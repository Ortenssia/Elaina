import { useEffect, useRef, useState } from "react";
import type { ModelChoiceGroup } from "../Service/settings/modelRoutePolicy";
import type { StardustAssistant as Assistant } from "../Service/stardustWorkspaceTypes";
import StardustModelSetPicker from "./StardustModelSetPicker";
import { Select } from "./ui/select";
import { Switch } from "./ui/switch";
import { Button } from "./ui/button";
import { Input, Textarea } from "./ui/input";
import { Disclosure } from "./ui/disclosure";
import { Checkbox } from "./ui/checkbox";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";
import { STARDUST_WEB_SEARCH_TOOL, stardustBuiltInTools, stardustToolName } from "../Service/stardustTools";
import type { StardustAssistantPreset, StardustAssistantToolGrant, StardustChatToolInfo } from "../Service/stardustChatTypes";

const sectionTitle = (tool: StardustChatToolInfo) =>
  tool.source === "mcp" ? `MCP · ${tool.serverName ?? ""}` : tool.source === "hub" ? "编码中枢" : "插件工具";

export default function StardustAssistantSettings({ assistant, groups, tools: catalog, presets, busy, onSave, onCreate, onRemove, onBusyChange }: {
  assistant: Assistant; groups: ModelChoiceGroup[]; tools: StardustChatToolInfo[]; presets: StardustAssistantPreset[]; busy: boolean;
  onSave: (draft: Assistant) => Promise<boolean>; onCreate: (draft: Assistant) => Promise<boolean>; onRemove: () => Promise<boolean>;
  onBusyChange?: (busy: boolean) => void;
}) {
  const [draft, setDraft] = useState(() => structuredClone(assistant));
  const [remove, setRemove] = useState(false), [message, setMessage] = useState("");
  const [picking, setPicking] = useState(false), pickLock = useRef(false);
  const mounted = useRef(true), generation = useRef(0), owner = useRef(assistant);
  owner.current = assistant;
  useEffect(() => { mounted.current = true; ++generation.current; pickLock.current = false; setPicking(false); return () => { mounted.current = false; ++generation.current; }; }, []);
  useEffect(() => { setDraft(structuredClone(assistant)); setRemove(false); }, [assistant.id, assistant.revision]);
  const display = <K extends keyof Assistant["display"]>(key: K, value: Assistant["display"][K]) => setDraft((previous) => ({ ...previous, display: { ...previous.display, [key]: value } }));
  const tools = draft.settings.tools ?? [];
  const external = catalog.filter((tool) => tool.source !== "builtin");
  const known = [...stardustBuiltInTools.map((tool) => tool.id), ...external.map((tool) => tool.id)];
  // Coding Hub tools, plugin tools, then each MCP server's tools under its name.
  const sections = [...external.reduce((groups, tool) => {
    const title = sectionTitle(tool);
    return groups.set(title, [...(groups.get(title) ?? []), tool]);
  }, new Map<string, StardustChatToolInfo[]>())];
  // Tools chosen earlier whose plugin is no longer installed stay until unchecked.
  const missing = tools.filter((id) => !known.includes(id));
  const toggleTool = (id: string, on: boolean) => setDraft((previous) => {
    const chosen = new Set(previous.settings.tools ?? []);
    if (on) chosen.add(id); else chosen.delete(id);
    return { ...previous, settings: { ...previous.settings, tools: [...known.filter((tool) => chosen.has(tool)), ...[...chosen].filter((tool) => !known.includes(tool))] } };
  });
  const [grants, setGrants] = useState<StardustAssistantToolGrant[]>([]);
  const grantsRead = useRef(0);
  const readGrants = () => {
    const request = ++grantsRead.current, id = assistant.id;
    void import("../Service/commandBus").then(({ commandBus }) => commandBus.getStardustAssistantToolGrants(id))
      .then((list) => { if (mounted.current && request === grantsRead.current) setGrants(list); })
      .catch((error) => { if (mounted.current && request === grantsRead.current) setMessage(`工具授权读取失败：${String(error)}`); });
  };
  useEffect(readGrants, [assistant.id, assistant.revision]);
  const revoke = async (tool: string) => {
    try {
      const { commandBus } = await import("../Service/commandBus");
      const list = await commandBus.revokeStardustAssistantTool(assistant.id, tool);
      ++grantsRead.current;
      if (mounted.current) { setGrants(list); setMessage(`已撤销「${stardustToolName(tool, catalog.find((item) => item.id === tool)?.name ?? tool)}」的授权，下次调用会再次询问。`); }
    } catch (error) { if (mounted.current) setMessage(`撤销授权失败：${String(error)}`); }
  };
  const chooseDirectory = async () => {
    if (pickLock.current || busy) return;
    pickLock.current = true; setPicking(true); onBusyChange?.(true);
    const life = generation.current, id = assistant.id, revision = assistant.revision;
    try {
      const { commandBus } = await import("../Service/commandBus");
      const path = await commandBus.pickStardustOutputDirectory(draft.outputDirectory ?? undefined);
      if (!mounted.current || life !== generation.current || owner.current.id !== id || owner.current.revision !== revision) return;
      if (path !== null) setDraft((previous) => ({ ...previous, outputDirectory: path }));
      setMessage(path === null ? "已取消选择文件夹。" : "保存设置后，导出时将从这个目录开始。");
    } catch (error) { if (mounted.current && life === generation.current) setMessage(String(error)); }
    finally { if (mounted.current && life === generation.current) { pickLock.current = false; setPicking(false); onBusyChange?.(false); } }
  };
  return <Disclosure data-stardust-chat-settings summary={<>助手设置 · {assistant.name}</>} onToggle={(event) => { if (event.currentTarget.open) readGrants(); }}>
    <fieldset disabled={busy || picking} className="mt-4 space-y-5 text-zinc-300">
      <label className="block space-y-1 text-xs">助手名称<Input aria-label="助手名称" maxLength={80} value={draft.name} onChange={(event) => setDraft({ ...draft, name: event.target.value })} /></label>
      <div className="space-y-2"><p className="text-xs text-zinc-400">新话题的默认模型</p><StardustModelSetPicker name="stardust-assistant-default-model" groups={groups} models={draft.settings.models} disabled={busy} onChange={(models) => setDraft({ ...draft, settings: { ...draft.settings, models } })} /></div>
      <label className="block space-y-1 text-xs">新话题的系统提示词<Textarea aria-label="助手系统提示词" rows={3} maxLength={12000} value={draft.settings.systemPrompt} onChange={(event) => setDraft({ ...draft, settings: { ...draft.settings, systemPrompt: event.target.value } })} /></label>
      <label className="block max-w-xs space-y-1 text-xs">上下文消息上限<Input aria-label="聊天上下文消息上限" type="number" min={2} max={200} value={draft.settings.maxContextMessages} onChange={(event) => setDraft({ ...draft, settings: { ...draft.settings, maxContextMessages: Number(event.target.value) } })} /></label>
      <div data-stardust-assistant-tools className="space-y-2">
        <p className="text-xs text-zinc-400">回答可调用的内置工具</p>
        <div className="grid gap-2 sm:grid-cols-2">
          {stardustBuiltInTools.map((tool) => <label key={tool.id} className="flex items-start gap-2 text-xs"><Checkbox aria-label={`聊天工具 ${tool.name}`} className="mt-0.5" checked={tools.includes(tool.id)} onCheckedChange={(checked) => toggleTool(tool.id, checked)} />
            <span><span className="block text-zinc-200">{tool.name}</span><span className="block text-[11px] leading-5 text-zinc-500">{tool.description}</span></span></label>)}
        </div>
        {sections.map(([title, group]) => <div key={title} data-stardust-tool-section={title} className="space-y-2">
          <p className="text-xs text-zinc-400">{title}</p>
          {title === "编码中枢" && <p className="text-[11px] leading-5 text-zinc-500">读取类工具直接运行；新建、追问、回答请求、合并等会改动仓库或运行插件的工具每次都等你批准。对「回答编码请求」或「合并编码任务」选择总是允许，等于让助手自己批准插件的权限请求或写入你的仓库。</p>}
          <div className="grid gap-2 sm:grid-cols-2">
            {group.map((tool) => <label key={tool.id} className="flex items-start gap-2 text-xs"><Checkbox aria-label={`聊天工具 ${tool.name}`} className="mt-0.5" checked={tools.includes(tool.id)} onCheckedChange={(checked) => toggleTool(tool.id, checked)} />
              <span><span className="block text-zinc-200">{tool.name}{tool.requiresApproval && <span className="ml-2 text-[10px] text-gold">调用前需要批准</span>}</span><span className="block text-[11px] leading-5 text-zinc-500">{tool.description}</span></span></label>)}
          </div>
        </div>)}
        {missing.length > 0 && <div className="grid gap-2 sm:grid-cols-2">
          {missing.map((id) => <label key={id} className="flex items-start gap-2 text-xs"><Checkbox aria-label={`聊天工具 ${id}`} className="mt-0.5" checked onCheckedChange={(checked) => toggleTool(id, checked)} />
            <span className="text-zinc-500">{id}（插件未安装或 MCP 服务器未连接，回答无法开始；请取消勾选或先连接）</span></label>)}
        </div>}
        {grants.length > 0 && <div data-stardust-assistant-grants className="space-y-1 text-xs"><p className="text-zinc-400">总是允许的工具</p>
          {grants.map((grant) => <div key={grant.tool} className="flex items-center gap-2"><span className="text-zinc-200">{stardustToolName(grant.tool, catalog.find((item) => item.id === grant.tool)?.name ?? grant.tool)}</span>
            <Button size="sm" variant="ghost" onClick={() => void revoke(grant.tool)}>撤销</Button></div>)}
        </div>}
        {tools.includes(STARDUST_WEB_SEARCH_TOOL) && <div className="space-y-1 text-xs"><span className="block text-zinc-400">联网搜索连接</span>
          <ModelRouteSelect name="stardust-assistant-search-model" route={draft.settings.searchRoute ?? { provider: "", model: "" }} groups={groups} optional emptyLabel="未选择搜索连接" emptyHint="联网搜索需要 DeepSeek 官方连接，保存时会验证。"
            onChange={(route) => setDraft((previous) => ({ ...previous, settings: { ...previous.settings, searchRoute: route.provider && route.model ? route : null } }))} /></div>}
        <label className="block max-w-xs space-y-1 text-xs">每次回答最多调用工具<Input aria-label="每次回答最多调用工具次数" type="number" min={1} max={32} value={draft.settings.maxToolCalls ?? 8} onChange={(event) => setDraft({ ...draft, settings: { ...draft.settings, maxToolCalls: Number(event.target.value) } })} /></label>
      </div>
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
        <div className="space-y-1 text-xs"><span className="block text-zinc-400">内容格式</span><Select aria-label="聊天内容格式" value={draft.display.renderMode} onChange={(val) => display("renderMode", val as "markdown" | "plain")} className="w-full" options={[{ value: "markdown", label: "Markdown" }, { value: "plain", label: "纯文本" }]} /></div>
        <label className="space-y-1 text-xs">字体大小<Input aria-label="聊天字体大小" type="number" min={12} max={24} value={draft.display.fontSize} onChange={(event) => display("fontSize", Number(event.target.value))} /></label>
        <div className="space-y-1 text-xs"><span className="block text-zinc-400">字体</span><Select aria-label="聊天字体" value={draft.display.fontFamily} onChange={(val) => display("fontFamily", val as Assistant["display"]["fontFamily"])} className="w-full" options={[{ value: "system", label: "系统字体" }, { value: "serif", label: "衬线字体" }, { value: "mono", label: "等宽字体" }]} /></div>
        <label className="space-y-1 text-xs">行距<Input aria-label="聊天行距" type="number" min={1.3} max={2.2} step={0.1} value={draft.display.lineHeight} onChange={(event) => display("lineHeight", Number(event.target.value))} /></label>
        <div className="space-y-1 text-xs"><span className="block text-zinc-400">内容宽度</span><Select aria-label="聊天内容宽度" value={draft.display.contentWidth} onChange={(val) => display("contentWidth", val as Assistant["display"]["contentWidth"])} className="w-full" options={[{ value: "comfortable", label: "舒适阅读" }, { value: "wide", label: "宽屏" }, { value: "full", label: "填满对话区域" }]} /></div>
      </div>
      <div className="flex flex-wrap gap-4 text-xs">{([['mathEnabled', '数学公式'], ['codeHighlight', '代码高亮'], ['codeWrap', '代码自动换行'], ['codeLineNumbers', '代码行号']] as const).map(([key, label]) => <label key={key} className="flex items-center gap-2"><Switch aria-label={label} checked={draft.display[key]} onCheckedChange={(checked) => display(key, checked)} />{label}</label>)}</div>
      <label className="block space-y-1 text-xs">导出目录（可选）<div className="flex gap-2"><Input aria-label="聊天导出目录" value={draft.outputDirectory ?? ""} onChange={(event) => setDraft({ ...draft, outputDirectory: event.target.value || null })} placeholder="每次导出时选择位置" /><Button onClick={() => void chooseDirectory()}>选择文件夹</Button></div></label>
      <p className="text-xs leading-6 text-zinc-500">显示设置应用于这个助手。模型、提示词、上下文与工具默认值用于新话题；已有话题保留创建时的设置，但在这里取消的工具对已有话题也立即停用。翻译不调用工具。导出时仍可选择文件名和位置。</p>
      {message && <p role="status" className="text-xs text-violet-200">{message}</p>}
      <div className="flex flex-wrap gap-2"><Button variant="accent" disabled={!draft.name.trim()} onClick={() => void onSave(draft)}>保存助手设置</Button><Button disabled={!draft.name.trim()} onClick={() => void onCreate({ ...draft, name: draft.name === assistant.name ? `${draft.name} 副本` : draft.name })}>新建助手</Button>{presets.map((preset) => <Button key={preset.id} data-stardust-assistant-preset={preset.id} title={preset.description}
        onClick={() => void onCreate({ ...draft, name: preset.name, settings: { ...draft.settings, systemPrompt: preset.systemPrompt, tools: preset.tools, maxToolCalls: preset.maxToolCalls, searchRoute: null } })}>新建{preset.name}助手</Button>)}{assistant.id !== "default" && <Button onClick={() => setRemove(true)}>移除助手</Button>}</div>
      {remove && <div role="alert" className="space-y-2 text-xs text-amber-200"><p>移除这个助手？已有话题会保留在默认助手下。</p><Button onClick={() => void onRemove()}>确认移除助手</Button><Button className="ml-2" onClick={() => setRemove(false)}>保留助手</Button></div>}
    </fieldset>
  </Disclosure>;
}
