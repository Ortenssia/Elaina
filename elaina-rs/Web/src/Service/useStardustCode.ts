import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { normalizeStardustConfig } from "./tts";
import { connectionKey, matchingCatalog, modelCatalogSourceId } from "./settings/modelCatalogState";
import type { ModelChoiceGroup } from "./settings/modelRoutePolicy";
import { isStardustCodePlugin, isStardustCodeRoute, isStardustCodeSession, isStardustCodeSessionSummary, isStardustCodeWorkspace, mergeStardustCodeSession, sameStardustCodeRoute, stardustCodeSummary, validStardustCodePrompt } from "./stardustCodeState";
import { isStardustCodeSessionLive, isStardustCodeTurnActive, type StardustCodeCatalogEntry, type StardustCodeCustomRegisterRequest, type StardustCodeHistoryEntry, type StardustCodePermission, type StardustCodePlugin, type StardustCodePluginConfig, type StardustCodeRoute, type StardustCodeRuntimeDiscovery, type StardustCodeRuntimeSelection, type StardustCodeSession, type StardustCodeSessionSummary, type StardustCodeWorkspace, type StardustCodeWorkspaceRequest } from "./stardustCodeTypes";

export const blankStardustCodeConfig = (): StardustCodePluginConfig => ({ defaultRoute: null, defaultReasoning: null, projectResources: false, inheritedEnvironmentKeys: [], turnTimeoutSeconds: 900 });
const order = <T extends { id: string; updatedAt: string }>(rows: T[]) => [...rows].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt) || a.id.localeCompare(b.id));

export function useStardustCode(onBusyChange?: (busy: boolean) => void) {
  const [catalog, setCatalog] = useState<StardustCodeCatalogEntry[]>([]), [plugins, setPlugins] = useState<StardustCodePlugin[]>([]), [workspaces, setWorkspaces] = useState<StardustCodeWorkspace[]>([]);
  const [sessions, setSessions] = useState<StardustCodeSessionSummary[]>([]), [session, setSession] = useState<StardustCodeSession | null>(null), [history, setHistory] = useState<StardustCodeHistoryEntry[]>([]), [historyNext, setHistoryNext] = useState<number | null>(null);
  const [pluginId, setPluginId] = useState(""), [workspaceId, setWorkspaceId] = useState(""), [pluginDraft, setPluginDraft] = useState({ enabled: false, config: blankStardustCodeConfig() });
  const [prompt, setPrompt] = useState(""), [route, setRoute] = useState<StardustCodeRoute>({ provider: "", model: "" }), [reasoning, setReasoning] = useState<string | null>(null);
  const [groups, setGroups] = useState<ModelChoiceGroup[]>([]), [runtime, setRuntime] = useState<StardustCodeRuntimeSelection>({ nodeExecutable: null, npmExecutable: null }), [discovery, setDiscovery] = useState<StardustCodeRuntimeDiscovery | null>(null);
  const [busy, setBusy] = useState(false), [loading, setLoading] = useState(false), [message, setMessage] = useState("");
  const alive = useRef(false), generation = useRef(0), lock = useRef(false), tokens = useRef({ plugins: 0, workspaces: 0, sessions: 0, detail: 0, options: 0, history: 0 });
  const selected = useRef(""), sessionRef = useRef(session), pluginsRef = useRef(plugins), workspacesRef = useRef(workspaces), sessionsRef = useRef(sessions), originalPlugin = useRef<StardustCodePlugin | null>(null);
  const pluginTouched = useRef(false), composerTouched = useRef(false), drafts = useRef(new Map<string, string>()), removedPlugins = useRef(new Set<string>()), removedSessions = useRef(new Set<string>());
  const form = useRef({ pluginId, workspaceId, pluginDraft, prompt, route, reasoning, runtime }); form.current = { pluginId, workspaceId, pluginDraft, prompt, route, reasoning, runtime };
  const current = (captured: number) => alive.current && captured === generation.current;
  const publishPlugins = useCallback((next: StardustCodePlugin[]) => { pluginsRef.current = order(next); setPlugins(pluginsRef.current); }, []);
  const publishWorkspaces = useCallback((next: StardustCodeWorkspace[]) => { workspacesRef.current = order(next); setWorkspaces(workspacesRef.current); }, []);
  const publishSessions = useCallback((next: StardustCodeSessionSummary[]) => { sessionsRef.current = order(next); setSessions(sessionsRef.current); }, []);
  const adoptPlugin = useCallback((next: StardustCodePlugin) => {
    if (!isStardustCodePlugin(next)) throw new Error("编码插件返回无效记录。");
    const known = pluginsRef.current.find((item) => item.id === next.id);
    if (known && known.revision > next.revision) return;
    publishPlugins([...pluginsRef.current.filter((item) => item.id !== next.id), next]);
    if (form.current.pluginId === next.id && !pluginTouched.current) { originalPlugin.current = next; setPluginDraft({ enabled: next.enabled, config: structuredClone(next.config) }); }
  }, [publishPlugins]);
  const adoptSession = useCallback((next: StardustCodeSession) => {
    if (!isStardustCodeSession(next) || removedSessions.current.has(next.id)) throw new Error("编码会话返回无效记录。");
    const known = sessionsRef.current.find((item) => item.id === next.id);
    if (!known || known.revision < next.revision) publishSessions([...sessionsRef.current.filter((item) => item.id !== next.id), stardustCodeSummary(next)]);
    if (selected.current !== next.id) return;
    const merged = mergeStardustCodeSession(sessionRef.current, next);
    if (merged !== sessionRef.current) { sessionRef.current = merged; setSession(merged); }
  }, [publishSessions]);
  const readSession = useCallback(async (reset = false) => {
    const id = selected.current; if (!id) return;
    const token = ++tokens.current.detail, captured = generation.current, revision = sessionRef.current?.revision ?? -1;
    try {
      const next = await commandBus.getStardustCodeSession(id);
      if (!current(captured) || token !== tokens.current.detail || selected.current !== id) return;
      if (next.id !== id) throw new Error("会话读取结果不匹配。");
      adoptSession(next);
      if (reset && sessionRef.current) { setRoute({ ...sessionRef.current.route }); setReasoning(sessionRef.current.reasoning); }
    } catch (error) { if (current(captured) && token === tokens.current.detail && selected.current === id && (sessionRef.current?.revision ?? -1) <= revision) setMessage(`编码会话读取失败：${String(error)}。已有输出和草稿已保留。`); }
    finally { if (current(captured) && token === tokens.current.detail) setLoading(false); }
  }, [adoptSession]);
  const refreshPlugins = useCallback(async () => {
    const token = ++tokens.current.plugins, captured = generation.current, known = new Set(pluginsRef.current.map((item) => item.id));
    try {
      const next = await commandBus.getStardustCodePlugins();
      if (!current(captured) || token !== tokens.current.plugins) return;
      if (!Array.isArray(next) || next.some((item) => !isStardustCodePlugin(item)) || new Set(next.map((item) => item.id)).size !== next.length) throw new Error("插件列表无效。");
      const merged = next.filter((item) => !removedPlugins.current.has(item.id)).map((item) => { const previous = pluginsRef.current.find((row) => row.id === item.id); return previous && previous.revision > item.revision ? previous : item; });
      publishPlugins([...merged, ...pluginsRef.current.filter((item) => !known.has(item.id) && !merged.some((row) => row.id === item.id))]);
      const active = pluginsRef.current.find((item) => item.id === form.current.pluginId);
      if (active && !pluginTouched.current) { originalPlugin.current = active; setPluginDraft({ enabled: active.enabled, config: structuredClone(active.config) }); }
    } catch (error) { if (current(captured) && token === tokens.current.plugins) setMessage(`插件读取失败：${String(error)}`); }
  }, [publishPlugins]);
  const refreshWorkspaces = useCallback(async () => {
    const token = ++tokens.current.workspaces, captured = generation.current, known = new Set(workspacesRef.current.map((item) => item.id));
    try {
      const next = await commandBus.getStardustCodeWorkspaces();
      if (!current(captured) || token !== tokens.current.workspaces) return;
      if (!Array.isArray(next) || next.some((item) => !isStardustCodeWorkspace(item)) || new Set(next.map((item) => item.id)).size !== next.length) throw new Error("工作区列表无效。");
      const merged = next.map((item) => { const previous = workspacesRef.current.find((row) => row.id === item.id); return previous && previous.revision > item.revision ? previous : item; });
      publishWorkspaces([...merged, ...workspacesRef.current.filter((item) => !known.has(item.id) && !merged.some((row) => row.id === item.id))]);
    } catch (error) { if (current(captured) && token === tokens.current.workspaces) setMessage(`工作区读取失败：${String(error)}`); }
  }, [publishWorkspaces]);
  const refreshSessions = useCallback(async () => {
    const token = ++tokens.current.sessions, captured = generation.current, known = new Set(sessionsRef.current.map((item) => item.id));
    try {
      const next = await commandBus.getStardustCodeSessions();
      if (!current(captured) || token !== tokens.current.sessions) return;
      if (!Array.isArray(next) || next.some((item) => !isStardustCodeSessionSummary(item)) || new Set(next.map((item) => item.id)).size !== next.length) throw new Error("会话列表无效。");
      const merged = next.filter((item) => !removedSessions.current.has(item.id)).map((item) => { const previous = sessionsRef.current.find((row) => row.id === item.id); return previous && previous.revision > item.revision ? previous : item; });
      publishSessions([...merged, ...sessionsRef.current.filter((item) => !known.has(item.id) && !merged.some((row) => row.id === item.id))]);
    } catch (error) { if (current(captured) && token === tokens.current.sessions) setMessage(`编码历史读取失败：${String(error)}`); }
  }, [publishSessions]);
  const loadOptions = useCallback(async () => {
    const token = ++tokens.current.options, captured = generation.current;
    try {
      const [config, models, entries] = await Promise.all([commandBus.getRuntimeConfig(), commandBus.getModelCatalog(), commandBus.getStardustCodeCatalog()]);
      const identities = await Promise.all(Object.entries(config.providers).map(async ([id, connection]) => [id, { key: connectionKey(connection), id: await modelCatalogSourceId(connection) }] as const));
      if (!current(captured) || token !== tokens.current.options) return;
      if (!Array.isArray(entries) || entries.some((entry) => typeof entry.id !== "string" || typeof entry.name !== "string")) throw new Error("编码插件目录无效。");
      setCatalog(entries); const identity = Object.fromEntries(identities);
      setGroups(Object.entries(config.providers).map(([id, connection]) => ({ provider: id, models: (matchingCatalog(models.providers[id], connection, identity[id])?.models ?? []).map((model) => ({ id: model.id })) })));
      if (!composerTouched.current && !selected.current) { const defaults = normalizeStardustConfig(config.stardust).workbench.code; setPluginId(defaults.defaultPluginId); setRoute({ ...(defaults.defaultModel ?? { provider: "", model: "" }) }); setReasoning(defaults.defaultReasoning); }
    } catch (error) { if (current(captured) && token === tokens.current.options) setMessage(`编码模型和目录读取失败：${String(error)}`); }
  }, []);
  const readHistory = useCallback(async (afterSeq = 0) => {
    const id = selected.current; if (!id) return;
    const token = ++tokens.current.history, captured = generation.current;
    try {
      const page = await commandBus.getStardustCodeHistory(id, afterSeq);
      if (!current(captured) || token !== tokens.current.history || selected.current !== id) return;
      if (!Array.isArray(page.entries) || page.entries.some((entry) => !Number.isSafeInteger(entry.seq) || entry.seq <= afterSeq || typeof entry.kind !== "string")) throw new Error("进程记录分页无效。");
      setHistory((previous) => afterSeq ? [...previous.filter((entry) => !page.entries.some((row) => row.seq === entry.seq)), ...page.entries].sort((a, b) => a.seq - b.seq) : page.entries); setHistoryNext(page.nextSeq);
    } catch (error) { if (current(captured) && token === tokens.current.history && selected.current === id) setMessage(`进程记录读取失败：${String(error)}`); }
  }, []);
  useEffect(() => {
    if (pluginTouched.current) return;
    const plugin = pluginsRef.current.find((item) => item.id === pluginId) ?? null;
    originalPlugin.current = plugin;
    setPluginDraft(plugin ? { enabled: plugin.enabled, config: structuredClone(plugin.config) } : { enabled: false, config: blankStardustCodeConfig() });
  }, [pluginId]);
  useEffect(() => {
    alive.current = true; const captured = ++generation.current; void loadOptions(); void refreshPlugins(); void refreshWorkspaces(); void refreshSessions();
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      if (!current(captured)) return;
      if (pluginsRef.current.some((item) => ["installing", "removing"].includes(item.installationStatus))) await refreshPlugins();
      if (workspacesRef.current.some((item) => item.status === "preparing")) await refreshWorkspaces();
      if (sessionsRef.current.some(isStardustCodeSessionLive)) { await refreshSessions(); await readSession(); }
      if (current(captured)) timer = setTimeout(() => void poll(), 1000);
    };
    timer = setTimeout(() => void poll(), 1000);
    return () => { alive.current = false; ++generation.current; clearTimeout(timer); onBusyChange?.(false); };
  }, [loadOptions, refreshPlugins, refreshWorkspaces, refreshSessions, readSession, onBusyChange]);
  const mutate = async (operation: () => Promise<void>) => {
    if (lock.current) return false;
    lock.current = true; setBusy(true); onBusyChange?.(true); setMessage(""); const captured = generation.current;
    try { await operation(); return true; } catch (error) { if (current(captured)) setMessage(`编码操作失败：${String(error)}。草稿与历史已保留；版本冲突时请重新读取后再提交。`); return false; }
    finally { lock.current = false; if (current(captured)) { onBusyChange?.(false); setBusy(false); } }
  };
  const selectPlugin = (id: string) => {
    if (lock.current) return;
    composerTouched.current = true; pluginTouched.current = false; setPluginId(id); const plugin = pluginsRef.current.find((item) => item.id === id) ?? null;
    originalPlugin.current = plugin; setPluginDraft(plugin ? { enabled: plugin.enabled, config: structuredClone(plugin.config) } : { enabled: false, config: blankStardustCodeConfig() });
    if (!form.current.route.provider && !form.current.route.model && plugin?.config.defaultRoute) setRoute({ ...plugin.config.defaultRoute });
    if (form.current.reasoning == null && plugin?.config.defaultReasoning) setReasoning(plugin.config.defaultReasoning);
  };
  const selectSession = (id: string) => {
    if (lock.current) return;
    if (selected.current) drafts.current.set(selected.current, form.current.prompt);
    selected.current = id; sessionRef.current = null; setSession(null); ++tokens.current.detail; ++tokens.current.history; setHistory([]); setHistoryNext(null); setPrompt(drafts.current.get(id) ?? ""); setMessage(""); setLoading(!!id);
    if (id) { void readSession(true); void readHistory(); }
  };
  const install = () => mutate(async () => {
    const entry = catalog.find((item) => item.id === form.current.pluginId); if (!entry || entry.kind === "custom_acp") throw new Error("请明确选择托管插件。");
    const captured = generation.current, known = pluginsRef.current.find((item) => item.id === entry.id);
    const next = await commandBus.installStardustCodePlugin({ kind: entry.kind, expectedRevision: known?.revision ?? null, runtime: structuredClone(form.current.runtime) });
    if (!current(captured)) return;
    if (next.id !== entry.id || next.kind !== entry.kind || next.installationStatus !== "installing") throw new Error("安装受理记录不匹配。");
    removedPlugins.current.delete(next.id); ++tokens.current.plugins; adoptPlugin(next); setMessage("安装请求已保存。等待真实安装与协议检查结果，应用需保持运行。");
  });
  const discoverRuntime = () => mutate(async () => {
    const captured = generation.current, next = await commandBus.discoverStardustCodeRuntime(structuredClone(form.current.runtime));
    if (current(captured)) { setDiscovery(next); setMessage(next.ready ? "Node 与 npm 已检查。尚未安装或启动任何插件。" : next.diagnostic ?? "运行环境尚不可用。"); }
  });
  const savePlugin = () => mutate(async () => {
    const original = originalPlugin.current; if (!original || original.id !== form.current.pluginId) throw new Error("请先读取已安装插件。");
    const request = { pluginId: original.id, expectedRevision: original.revision, ...structuredClone(form.current.pluginDraft) }, captured = generation.current;
    const next = await commandBus.saveStardustCodePlugin(request); if (!current(captured)) return;
    if (next.id !== original.id || next.revision !== original.revision + 1 || next.enabled !== request.enabled || JSON.stringify(next.config) !== JSON.stringify(request.config)) throw new Error("插件保存确认不匹配。");
    pluginTouched.current = false; ++tokens.current.plugins; adoptPlugin(next); setMessage(request.enabled ? "插件配置已保存。正在执行的轮次保留快照，后续新轮次或恢复会话使用新配置。" : "插件已禁用，相关进程将停止；工作区与历史保留。");
  });
  const probePlugin = () => mutate(async () => { const plugin = originalPlugin.current; if (!plugin) throw new Error("请先读取插件。"); const captured = generation.current, next = await commandBus.probeStardustCodePlugin(plugin.id, plugin.revision); if (current(captured)) { if (next.id !== plugin.id) throw new Error("检查结果不匹配。"); ++tokens.current.plugins; adoptPlugin(next); setMessage("已受理插件检查，请查看实际协议状态。"); } });
  const registerCustom = (request: StardustCodeCustomRegisterRequest) => mutate(async () => {
    const captured = generation.current, next = await commandBus.registerStardustCodeCustom(structuredClone(request)); if (!current(captured)) return;
    if (next.id !== request.id || next.kind !== "custom_acp" || next.installationStatus !== "installing") throw new Error("自定义插件受理记录不匹配。");
    removedPlugins.current.delete(next.id); ++tokens.current.plugins; adoptPlugin(next); setMessage("自定义 ACP 插件已受理，等待实际初始化检查；不会自动启动任务。");
  });
  const removePlugin = () => mutate(async () => { const plugin = originalPlugin.current; if (!plugin) throw new Error("请先选择插件。"); const captured = generation.current, result = await commandBus.removeStardustCodePlugin(plugin.id, plugin.revision); if (!current(captured)) return; if (!result.success || !result.removed) throw new Error("服务未确认移除插件。"); removedPlugins.current.add(plugin.id); ++tokens.current.plugins; publishPlugins(pluginsRef.current.filter((item) => item.id !== plugin.id)); originalPlugin.current = null; pluginTouched.current = false; setMessage("插件已移除，已有会话历史保留。"); });
  const prepareWorkspace = (request: StardustCodeWorkspaceRequest) => mutate(async () => { const captured = generation.current, next = await commandBus.prepareStardustCodeWorkspace(structuredClone(request)); if (!current(captured)) return; if (!isStardustCodeWorkspace(next) || next.status !== "preparing" || next.name !== request.name) throw new Error("工作区准备记录不匹配。"); ++tokens.current.workspaces; publishWorkspaces([...workspacesRef.current.filter((item) => item.id !== next.id), next]); setWorkspaceId(next.id); setMessage("工作区准备请求已保存。实际 Git worktree 就绪后才能启动。"); });
  const start = () => mutate(async () => {
    const input = structuredClone(form.current), plugin = pluginsRef.current.find((item) => item.id === input.pluginId), workspace = workspacesRef.current.find((item) => item.id === input.workspaceId);
    if (!plugin?.enabled || plugin.installationStatus !== "ready" || !plugin.probe?.ready) throw new Error("请选择已安装、检查通过并启用的插件。");
    if (workspace?.status !== "ready") throw new Error("请选择实际就绪的 Git 工作区。");
    if (!validStardustCodePrompt(input.prompt) || !isStardustCodeRoute(input.route)) throw new Error("请明确选择模型，并填写 1–12000 字符的任务描述。");
    const captured = generation.current, next = await commandBus.startStardustCodeSession({ pluginId: plugin.id, expectedPluginRevision: plugin.revision, workspaceId: workspace.id, expectedWorkspaceRevision: workspace.revision, route: input.route, reasoning: input.reasoning, prompt: input.prompt });
    if (!current(captured)) return;
    if (!isStardustCodeSession(next) || next.status !== "starting" || next.plugin.id !== plugin.id || next.plugin.revision !== plugin.revision || next.workspace.id !== workspace.id || next.workspace.revision !== workspace.revision || next.turns.length !== 1 || next.turns[0].status !== "queued" || next.turns[0].prompt !== input.prompt || !sameStardustCodeRoute(next.turns[0].route, input.route) || next.turns[0].reasoning !== input.reasoning) throw new Error("启动受理与提交内容不匹配，请读取历史检查。");
    ++tokens.current.sessions; selected.current = next.id; sessionRef.current = null; ++tokens.current.detail; ++tokens.current.history; setHistory([]); setHistoryNext(null); adoptSession(next); setPrompt(""); setMessage("会话已受理，正在初始化插件；首轮尚未完成。可以切换工作区，应用需保持运行。"); await readSession();
  });
  const send = () => mutate(async () => {
    const original = sessionRef.current, input = structuredClone(form.current); if (!original || original.id !== selected.current || original.status !== "ready") throw new Error("请等待当前会话就绪，或显式恢复会话。");
    if (!validStardustCodePrompt(input.prompt) || !isStardustCodeRoute(input.route)) throw new Error("请明确选择模型并填写任务描述。");
    const captured = generation.current, next = await commandBus.sendStardustCodePrompt({ sessionId: original.id, expectedRevision: original.revision, route: input.route, reasoning: input.reasoning, prompt: input.prompt }); if (!current(captured)) return;
    const turn = next.turns?.[next.turns.length - 1]; if (next.id !== original.id || !isStardustCodeSession(next) || next.turns.length !== original.turns.length + 1 || !turn || turn.prompt !== input.prompt || turn.status !== "queued" || !sameStardustCodeRoute(turn.route, input.route) || turn.reasoning !== input.reasoning) throw new Error("新一轮受理记录不匹配，请读取会话检查。");
    ++tokens.current.detail; adoptSession(next); setPrompt(""); drafts.current.delete(original.id); setMessage("新一轮已排队，等待插件的真实完成状态。");
  });
  const sessionOperation = (operation: "cancel" | "close" | "resume") => mutate(async () => {
    const original = sessionRef.current; if (!original || original.id !== selected.current) throw new Error("请先读取会话。"); const captured = generation.current;
    const next = operation === "cancel" ? await commandBus.cancelStardustCodeTurn(original.id, original.currentTurnId ?? "", original.revision) : operation === "close" ? await commandBus.closeStardustCodeSession(original.id, original.revision) : await commandBus.resumeStardustCodeSession(original.id, original.revision);
    if (!current(captured)) return; if (next.id !== original.id || !isStardustCodeSession(next)) throw new Error("会话操作确认不匹配。");
    ++tokens.current.detail; adoptSession(next); setMessage(operation === "resume" ? "已受理显式恢复，等待插件就绪；历史描述不会重放。" : operation === "cancel" ? "已受理停止本轮。输出与文件更改保留，等待真实取消状态。" : "已受理停止会话。工作区与历史保留，等待进程退出状态。");
  });
  const answerPermission = (ticket: StardustCodePermission, optionId: string) => mutate(async () => {
    const original = sessionRef.current, currentTicket = original?.turns.flatMap((turn) => turn.permissions).find((item) => item.id === ticket.id);
    if (!original || original.id !== selected.current || ticket.sessionId !== original.id || ticket.processGeneration !== original.processGeneration || !currentTicket || currentTicket.status !== "pending" || JSON.stringify(currentTicket) !== JSON.stringify(ticket) || !ticket.options.some((option) => option.id === optionId)) throw new Error("权限请求已改变，请重新读取会话。");
    const captured = generation.current, next = await commandBus.answerStardustCodePermission({ sessionId: original.id, permissionId: ticket.id, expectedRevision: ticket.revision, optionId });
    if (!current(captured)) return; if (next.id !== original.id || !isStardustCodeSession(next)) throw new Error("权限答复确认无效。");
    const answered = next.turns.flatMap((turn) => turn.permissions).find((item) => item.id === ticket.id); if (!answered || answered.status === "pending" || answered.selectedOption !== optionId) throw new Error("服务未确认消费权限请求，请读取状态。");
    ++tokens.current.detail; adoptSession(next); setMessage(answered.status === "delivery_failed" ? "选择已消费，但未能送达插件；不会重复发送，请检查会话记录。" : "这次权限选择已记录，不会自动重复回答。");
  });
  const deleteSession = () => mutate(async () => { const original = sessionRef.current; if (!original) return; const captured = generation.current, result = await commandBus.deleteStardustCodeSession(original.id, original.revision); if (!current(captured)) return; if (!result.success || !result.removed) throw new Error("服务未确认删除会话记录。"); removedSessions.current.add(original.id); ++tokens.current.sessions; publishSessions(sessionsRef.current.filter((item) => item.id !== original.id)); selected.current = ""; sessionRef.current = null; ++tokens.current.detail; ++tokens.current.history; setSession(null); setHistory([]); setHistoryNext(null); setPrompt(""); setMessage("会话记录已删除。"); });
  return { catalog, plugins, workspaces, sessions, session, history, historyNext, pluginId, workspaceId, pluginDraft, prompt, route, reasoning, runtime, discovery, groups, busy, loading, message,
    selectPlugin, setWorkspaceId, setPluginDraft: (patch: Partial<typeof pluginDraft>) => { pluginTouched.current = true; setPluginDraft((previous) => ({ ...previous, ...patch })); },
    setPrompt: (value: string) => { composerTouched.current = true; setPrompt(value); }, setRoute: (value: StardustCodeRoute) => { composerTouched.current = true; setRoute(value); }, setReasoning: (value: string | null) => { composerTouched.current = true; setReasoning(value); },
    setRuntime, selectSession, newSession: () => selectSession(""), loadOptions, refreshPlugins, refreshWorkspaces, refreshSessions, readSession, readHistory, install, discoverRuntime, savePlugin, probePlugin, registerCustom, removePlugin, prepareWorkspace, start, send,
    rereadPlugin: () => { pluginTouched.current = false; void refreshPlugins(); }, cancel: () => sessionOperation("cancel"), close: () => sessionOperation("close"), resume: () => sessionOperation("resume"), answerPermission, deleteSession,
    activeTurn: session?.turns.find((turn) => turn.id === session.currentTurnId && isStardustCodeTurnActive(turn)) ?? null };
}
