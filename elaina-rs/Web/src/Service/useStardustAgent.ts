import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { normalizeStardustConfig } from "./tts";
import { connectionKey, matchingCatalog, modelCatalogSourceId } from "./settings/modelCatalogState";
import type { ModelChoiceGroup } from "./settings/modelRoutePolicy";
import { isStardustAgentActive, type StardustAgentAssistant, type StardustAgentAssistantDraft, type StardustAgentModelRoute, type StardustAgentTask, type StardustAgentToolInfo } from "./stardustAgentTypes";
import { isStardustAgentAssistant, isStardustAgentTask, mergeStardustAgentTask, sameStardustAgentDraft, sameStardustAgentRoute, sameStardustAgentTools, stardustAgentAssistantDraft } from "./stardustAgentState";

const blankAssistant = (route: StardustAgentModelRoute | null = null): StardustAgentAssistantDraft => ({ name: "", systemPrompt: "", route: { ...(route ?? { provider: "", model: "" }) }, searchRoute: null, tools: [], maxIterations: 8, maxContextMessages: 40 });
const order = <T extends { id: string; updatedAt: string }>(rows: T[]) => [...rows].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt) || a.id.localeCompare(b.id));

export function useStardustAgent(onBusyChange?: (busy: boolean) => void) {
  const [assistants, setAssistants] = useState<StardustAgentAssistant[]>([]), [assistant, setAssistant] = useState<StardustAgentAssistant | null>(null), [draft, setDraft] = useState(blankAssistant);
  const [tasks, setTasks] = useState<StardustAgentTask[]>([]), [selectedTaskId, setSelectedTaskId] = useState("");
  const [prompt, setPrompt] = useState(""), [route, setRoute] = useState<StardustAgentModelRoute>({ provider: "", model: "" }), [tools, setTools] = useState<string[]>([]), [parentId, setParentId] = useState<string | null>(null);
  const [catalog, setCatalog] = useState<StardustAgentToolInfo[]>([]), [groups, setGroups] = useState<ModelChoiceGroup[]>([]);
  const [loading, setLoading] = useState(true), [busy, setBusy] = useState(false), [message, setMessage] = useState("");
  const [assistantLoading, setAssistantLoading] = useState(false);
  const alive = useRef(false), generation = useRef(0), lock = useRef(false), tasksToken = useRef(0), taskToken = useRef(0), assistantsToken = useRef(0), assistantToken = useRef(0), optionsToken = useRef(0);
  const tasksRef = useRef<StardustAgentTask[]>([]), assistantsRef = useRef<StardustAgentAssistant[]>([]), assistantRef = useRef<StardustAgentAssistant | null>(null), assistantId = useRef(""), selectedId = useRef(""), defaultRoute = useRef<StardustAgentModelRoute | null>(null);
  const deletedTasks = useRef(new Set<string>()), deletedAssistants = useRef(new Set<string>()), editorTouched = useRef(false);
  const input = useRef({ prompt, route, tools, parentId }), draftRef = useRef(draft);
  input.current = { prompt, route, tools, parentId }; draftRef.current = draft;
  const current = (captured: number) => alive.current && captured === generation.current;
  const publishTasks = useCallback((next: StardustAgentTask[]) => { tasksRef.current = order(next); setTasks(tasksRef.current); }, []);
  const publishAssistants = useCallback((next: StardustAgentAssistant[]) => { assistantsRef.current = order(next); setAssistants(assistantsRef.current); }, []);
  const selectTask = useCallback((id: string) => { selectedId.current = id; ++taskToken.current; setSelectedTaskId(id); }, []);
  const adoptTask = useCallback((incoming: StardustAgentTask) => {
    if (!isStardustAgentTask(incoming) || deletedTasks.current.has(incoming.id)) throw new Error("Agent 任务读取结果无效。");
    const previous = tasksRef.current.find((task) => task.id === incoming.id), next = mergeStardustAgentTask(previous, incoming);
    if (next && next !== previous) publishTasks([...tasksRef.current.filter((task) => task.id !== next.id), next]);
  }, [publishTasks]);
  const applyAssistant = useCallback((next: StardustAgentAssistant) => {
    const sameAssistant = assistantRef.current?.id === next.id;
    assistantId.current = next.id; assistantRef.current = next; setAssistant(next); setDraft(stardustAgentAssistantDraft(next)); editorTouched.current = false;
    setRoute({ ...next.route }); setTools((previous) => sameAssistant ? previous.filter((tool) => next.tools.includes(tool)) : []); setParentId(null);
  }, []);
  const newAssistant = useCallback(() => {
    if (lock.current) return;
    ++assistantToken.current; assistantId.current = ""; assistantRef.current = null; setAssistant(null); setDraft(blankAssistant(defaultRoute.current)); editorTouched.current = false;
    setTools([]); setParentId(null); setMessage(""); setAssistantLoading(false);
  }, []);
  const readAssistant = useCallback(async (id = assistantId.current) => {
    if (!id || lock.current) return;
    const token = ++assistantToken.current, captured = generation.current;
    assistantId.current = id; setAssistantLoading(true);
    try {
      const next = await commandBus.getStardustAgentAssistant(id);
      if (!current(captured) || token !== assistantToken.current || assistantId.current !== id) return;
      if (!isStardustAgentAssistant(next) || next.id !== id || deletedAssistants.current.has(id)) throw new Error("助手读取结果不匹配。");
      const known = assistantsRef.current.find((item) => item.id === id);
      if (known && known.revision > next.revision) throw new Error("助手读取版本已过期，请重新读取。");
      publishAssistants([...assistantsRef.current.filter((item) => item.id !== id), next]); applyAssistant(next); setMessage("已读取保存的助手。运行使用保存的提示词和允许工具。");
    } catch (error) { if (current(captured) && token === assistantToken.current && assistantId.current === id) { assistantId.current = assistantRef.current?.id ?? ""; setMessage(`助手读取失败：${String(error)}。草稿已保留。`); } }
    finally { if (current(captured) && token === assistantToken.current) setAssistantLoading(false); }
  }, [applyAssistant, publishAssistants]);
  const refreshAssistants = useCallback(async () => {
    const token = ++assistantsToken.current, captured = generation.current, knownAtRead = new Set(assistantsRef.current.map((item) => item.id));
    try {
      const next = await commandBus.getStardustAgentAssistants();
      if (!current(captured) || token !== assistantsToken.current) return;
      if (!Array.isArray(next) || next.some((item) => !isStardustAgentAssistant(item)) || new Set(next.map((item) => item.id)).size !== next.length) throw new Error("助手列表格式无效。");
      const merged = next.filter((item) => !deletedAssistants.current.has(item.id)).map((item) => {
        const previous = assistantsRef.current.find((old) => old.id === item.id); return previous && previous.revision > item.revision ? previous : item;
      });
      publishAssistants([...merged, ...assistantsRef.current.filter((item) => !knownAtRead.has(item.id) && !merged.some((row) => row.id === item.id) && !deletedAssistants.current.has(item.id))]);
    } catch (error) { if (current(captured) && token === assistantsToken.current) setMessage(`助手列表读取失败：${String(error)}`); }
  }, [publishAssistants]);
  const refreshTasks = useCallback(async () => {
    const token = ++tasksToken.current, captured = generation.current, known = new Set(tasksRef.current.map((task) => task.id));
    try {
      const next = await commandBus.getStardustAgentTasks();
      if (!current(captured) || token !== tasksToken.current) return;
      if (!Array.isArray(next) || next.some((item) => !isStardustAgentTask(item)) || new Set(next.map((item) => item.id)).size !== next.length) throw new Error("任务列表格式无效。");
      const merged = next.filter((task) => !deletedTasks.current.has(task.id)).map((task) => mergeStardustAgentTask(tasksRef.current.find((old) => old.id === task.id), task)!);
      publishTasks([...merged, ...tasksRef.current.filter((task) => !known.has(task.id) && !merged.some((item) => item.id === task.id) && !deletedTasks.current.has(task.id))]);
      if (!tasksRef.current.some((task) => task.id === selectedId.current)) selectTask(tasksRef.current[0]?.id ?? "");
    } catch (error) { if (current(captured) && token === tasksToken.current) setMessage(`任务列表读取失败：${String(error)}。重新读取不会重新运行工具。`); }
    finally { if (current(captured) && token === tasksToken.current) setLoading(false); }
  }, [publishTasks, selectTask]);
  const readTask = useCallback(async () => {
    const id = selectedId.current;
    if (!id) return;
    const token = ++taskToken.current, captured = generation.current, sequenceAtRead = tasksRef.current.find((task) => task.id === id)?.seq ?? -1;
    try {
      const next = await commandBus.getStardustAgentTask(id);
      if (!current(captured) || token !== taskToken.current || selectedId.current !== id) return;
      if (next.id !== id) throw new Error("读取到了其他 Agent 任务。");
      adoptTask(next);
    } catch (error) { if (current(captured) && token === taskToken.current && selectedId.current === id && (tasksRef.current.find((task) => task.id === id)?.seq ?? -1) <= sequenceAtRead) setMessage(`任务读取失败：${String(error)}。已有记录已保留。`); }
  }, [adoptTask]);
  const loadOptions = useCallback(async () => {
    const token = ++optionsToken.current, captured = generation.current;
    try {
      const [config, models, tools] = await Promise.all([commandBus.getRuntimeConfig(), commandBus.getModelCatalog(), commandBus.getStardustAgentTools()]);
      const identities = await Promise.all(Object.entries(config.providers).map(async ([id, connection]) => [id, { key: connectionKey(connection), id: await modelCatalogSourceId(connection) }] as const));
      if (!current(captured) || token !== optionsToken.current) return;
      if (!Array.isArray(tools) || new Set(tools.map((tool) => tool.id)).size !== tools.length || tools.some((tool) => typeof tool.id !== "string" || !tool.id.startsWith("capability.stardust_") || typeof tool.name !== "string" || typeof tool.description !== "string" || typeof tool.requiresSearchRoute !== "boolean")) throw new Error("工具目录格式无效。");
      const identity = Object.fromEntries(identities); setCatalog(tools);
      setGroups(Object.entries(config.providers).map(([id, connection]) => ({ provider: id, models: (matchingCatalog(models.providers[id], connection, identity[id])?.models ?? []).map((model) => ({ id: model.id })) })));
      defaultRoute.current = normalizeStardustConfig(config.stardust).workbench.agent.defaultModel;
      if (!assistantId.current && !editorTouched.current) setDraft(blankAssistant(defaultRoute.current));
    } catch (error) { if (current(captured) && token === optionsToken.current) setMessage(`Agent 模型和工具读取失败：${String(error)}`); }
  }, []);
  useEffect(() => {
    alive.current = true; const captured = ++generation.current;
    void refreshAssistants(); void refreshTasks(); void loadOptions();
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => { if (!current(captured)) return; if (tasksRef.current.some(isStardustAgentActive)) { await refreshTasks(); await readTask(); } if (current(captured)) timer = setTimeout(() => void poll(), 1000); };
    timer = setTimeout(() => void poll(), 1000);
    return () => { alive.current = false; ++generation.current; clearTimeout(timer); onBusyChange?.(false); };
  }, [refreshAssistants, refreshTasks, loadOptions, readTask, onBusyChange]);
  useEffect(() => { if (selectedTaskId) void readTask(); }, [selectedTaskId, readTask]);
  const mutate = async (operation: () => Promise<void>) => {
    if (lock.current) return false;
    lock.current = true; onBusyChange?.(true); setBusy(true); setMessage(""); const captured = generation.current;
    try { await operation(); return true; }
    catch (error) { if (current(captured)) setMessage(`Agent 操作失败：${String(error)}。草稿和任务记录已保留；版本冲突时请重新读取后编辑。`); return false; }
    finally { lock.current = false; onBusyChange?.(false); if (current(captured)) setBusy(false); }
  };
  const saveAssistant = () => mutate(async () => {
    const original = assistantRef.current, request = structuredClone(draftRef.current), captured = generation.current;
    if ((original?.id ?? "") !== assistantId.current) throw new Error("请等待助手读取完成。");
    const next = original ? await commandBus.saveStardustAgentAssistant(original.id, original.revision, request) : await commandBus.createStardustAgentAssistant(request);
    if (!current(captured)) return;
    if (!isStardustAgentAssistant(next) || !sameStardustAgentDraft(next, request) || (original ? next.id !== original.id || next.revision !== original.revision + 1 : next.revision !== 1)) throw new Error("助手保存确认与草稿不匹配，请读取助手列表检查。");
    const newer = assistantsRef.current.find((item) => item.id === next.id && item.revision > next.revision);
    ++assistantToken.current; ++assistantsToken.current; publishAssistants([...assistantsRef.current.filter((item) => item.id !== next.id), newer ?? next]); applyAssistant(next);
    setMessage(newer ? "助手保存已确认，但已有更新版本。当前草稿已保留，请重新读取助手后继续编辑。" : "Stardust 助手已保存，允许工具需在运行时明确选择。");
  });
  const deleteAssistant = () => mutate(async () => {
    const original = assistantRef.current, captured = generation.current;
    if (!original) return;
    if (original.id !== assistantId.current) throw new Error("请等待助手读取完成。");
    const result = await commandBus.deleteStardustAgentAssistant(original.id, original.revision);
    if (!current(captured)) return;
    if (!result.success || !result.deleted) throw new Error("服务未确认删除助手。");
    deletedAssistants.current.add(original.id); ++assistantsToken.current; ++assistantToken.current;
    publishAssistants(assistantsRef.current.filter((item) => item.id !== original.id)); assistantId.current = ""; assistantRef.current = null; setAssistant(null); setDraft(blankAssistant(defaultRoute.current)); setTools([]); setParentId(null); setMessage("助手已删除，历史任务保留启动时的助手快照。");
  });
  const start = () => mutate(async () => {
    const original = assistantRef.current, request = structuredClone(input.current), captured = generation.current;
    if (!original) throw new Error("请先保存或选择一个助手。");
    if (original.id !== assistantId.current) throw new Error("请等待助手读取完成。");
    if (!request.prompt.trim() || request.prompt.includes("\0") || Array.from(request.prompt).length > 12000) throw new Error("任务描述须为 1–12000 个字符，且不能含空字符。");
    if (!request.route.provider.trim() || !request.route.model.trim()) throw new Error("请明确选择运行模型。");
    const next = await commandBus.startStardustAgent({ assistantId: original.id, expectedRevision: original.revision, ...request });
    if (!current(captured)) return;
    if (!isStardustAgentTask(next) || next.status !== "queued" || next.seq !== 0 || next.revision !== 1 || next.output !== "" || next.toolRecords.length !== 0 || next.error != null || next.assistantId !== original.id || next.assistantRevision !== original.revision
      || !sameStardustAgentDraft(next.assistant, original) || next.prompt !== request.prompt || !sameStardustAgentRoute(next.route, request.route) || !sameStardustAgentTools(next.tools, request.tools) || (next.parentId ?? null) !== request.parentId) throw new Error("启动确认与提交内容不匹配，请重新读取任务列表。");
    adoptTask(next); selectTask(next.id); setPrompt(""); setParentId(null); setMessage("任务已保存，可切换工作区或关闭此窗口（应用保持运行）。退出或重启应用会中断未完成任务，工具不会自动重放。");
  });
  const selectedTask = tasks.find((task) => task.id === selectedTaskId) ?? null;
  const cancel = () => mutate(async () => {
    const id = selectedId.current, captured = generation.current;
    if (!id) return;
    const next = await commandBus.cancelStardustAgent(id);
    if (!current(captured)) return;
    if (next.id !== id || !isStardustAgentTask(next) || isStardustAgentActive(next)) throw new Error("停止确认无效，请重新读取任务。");
    ++taskToken.current; adoptTask(next); setMessage("已读取停止结果；工具执行记录保留真实状态。");
  });
  const deleteTask = () => mutate(async () => {
    const id = selectedId.current, captured = generation.current;
    if (!id) return;
    const result = await commandBus.deleteStardustAgentTask(id);
    if (!current(captured)) return;
    if (!result.success || !result.deleted) throw new Error("服务未确认删除任务。");
    deletedTasks.current.add(id); ++tasksToken.current; ++taskToken.current; publishTasks(tasksRef.current.filter((task) => task.id !== id)); selectTask(tasksRef.current[0]?.id ?? ""); setMessage("任务记录已删除。");
  });
  const reusePrompt = () => {
    if (lock.current || !selectedTask) return;
    setPrompt(selectedTask.prompt); setRoute({ ...selectedTask.route }); setTools(selectedTask.tools.filter((tool) => assistantRef.current?.tools.includes(tool))); setParentId(null);
    setMessage("原描述已填入。点击运行将创建新任务；请核对当前助手与工具选择。");
  };
  const continueTask = () => {
    if (lock.current || !selectedTask || selectedTask.status !== "completed" || selectedTask.assistantId !== assistantRef.current?.id) return;
    setParentId(selectedTask.id); setMessage("已选择此任务作为上下文。填写新描述并点击运行，会创建新的任务。");
  };
  return { assistants, assistant, draft, setDraft: (patch: Partial<StardustAgentAssistantDraft>) => { editorTouched.current = true; setDraft((previous) => ({ ...previous, ...patch })); }, newAssistant, readAssistant, refreshAssistants, saveAssistant, deleteAssistant,
    tasks, selectedTask, selectTask, refreshTasks, readTask, deleteTask, prompt, setPrompt, route, setRoute, tools, setTools, parentId, setParentId, catalog, groups, loading, assistantLoading, busy, message, loadOptions, start, cancel, reusePrompt, continueTask };
}
