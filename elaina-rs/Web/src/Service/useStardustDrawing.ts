import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { normalizeStardustConfig } from "./tts";
import { connectionKey, matchingCatalog, modelCatalogSourceId } from "./settings/modelCatalogState";
import type { ModelChoiceGroup } from "./settings/modelRoutePolicy";
import { isStardustDrawingActive, type StardustDrawingJob, type StardustDrawingRoute } from "./stardustDrawingTypes";
import { isStardustDrawingJob, mergeStardustDrawingJob, stardustDrawingImageUrl } from "./stardustDrawingState";

const sort = (jobs: StardustDrawingJob[]) => [...jobs].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt) || a.id.localeCompare(b.id));
const emptyRoute = { provider: "", model: "" };

export function useStardustDrawing(onBusyChange?: (busy: boolean) => void) {
  const [jobs, setJobs] = useState<StardustDrawingJob[]>([]);
  const [selectedId, setSelectedId] = useState("");
  const [prompt, setPrompt] = useState("");
  const [route, setRoute] = useState<StardustDrawingRoute>(emptyRoute);
  const [size, setSize] = useState("");
  const [quality, setQuality] = useState("");
  const [groups, setGroups] = useState<ModelChoiceGroup[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [imageUrl, setImageUrl] = useState("");
  const [imageError, setImageError] = useState("");
  const [imageLoading, setImageLoading] = useState(false);
  const alive = useRef(false), generation = useRef(0), listToken = useRef(0), readToken = useRef(0), imageToken = useRef(0), optionsToken = useRef(0);
  const jobsRef = useRef<StardustDrawingJob[]>([]), selectedRef = useRef(""), lock = useRef(false), routeEdited = useRef(false), deleted = useRef(new Set<string>());
  const draft = useRef({ prompt, route, size, quality });
  draft.current = { prompt, route, size, quality };
  const current = (captured: number) => alive.current && captured === generation.current;
  const publish = useCallback((next: StardustDrawingJob[]) => { jobsRef.current = sort(next); setJobs(jobsRef.current); }, []);
  const adopt = useCallback((incoming: StardustDrawingJob) => {
    if (!isStardustDrawingJob(incoming) || deleted.current.has(incoming.id)) throw new Error("绘图任务读取结果无效。");
    const previous = jobsRef.current.find((job) => job.id === incoming.id);
    const next = mergeStardustDrawingJob(previous, incoming);
    if (next && next !== previous) publish([...jobsRef.current.filter((job) => job.id !== next.id), next]);
  }, [publish]);
  const select = useCallback((id: string) => {
    selectedRef.current = id;
    ++readToken.current; ++imageToken.current;
    setSelectedId(id); setImageUrl(""); setImageError(""); setImageLoading(false);
  }, []);

  const refresh = useCallback(async () => {
    const token = ++listToken.current, captured = generation.current;
    const knownAtRead = new Set(jobsRef.current.map((job) => job.id));
    try {
      const incoming = await commandBus.getStardustDrawingJobs();
      if (!current(captured) || token !== listToken.current) return;
      if (!Array.isArray(incoming) || incoming.some((job) => !isStardustDrawingJob(job)) || new Set(incoming.map((job) => job.id)).size !== incoming.length) throw new Error("绘图列表格式无效。");
      const next = incoming.filter((job) => !deleted.current.has(job.id)).map((job) => mergeStardustDrawingJob(jobsRef.current.find((old) => old.id === job.id), job)!);
      // A list read can start before a durable start acknowledgement. Keep those
      // known rows; explicit delete is the only local operation that removes them.
      publish([...next, ...jobsRef.current.filter((job) => !knownAtRead.has(job.id) && !next.some((item) => item.id === job.id) && !deleted.current.has(job.id))]);
      if (!jobsRef.current.some((job) => job.id === selectedRef.current)) select(jobsRef.current[0]?.id ?? "");
    } catch (error) {
      if (current(captured) && token === listToken.current) setMessage(`绘图列表读取失败：${String(error)}。可重新读取，生成不会重启。`);
    } finally { if (current(captured) && token === listToken.current) setLoading(false); }
  }, [publish, select]);

  const readJob = useCallback(async () => {
    const id = selectedRef.current;
    if (!id) return;
    const token = ++readToken.current, captured = generation.current;
    try {
      const job = await commandBus.getStardustDrawingJob(id);
      if (!current(captured) || token !== readToken.current || selectedRef.current !== id) return;
      if (job.id !== id) throw new Error("读取到了其他绘图任务。");
      adopt(job);
    } catch (error) { if (current(captured) && token === readToken.current && selectedRef.current === id) setMessage(`绘图任务读取失败：${String(error)}。草稿和已保存任务已保留。`); }
  }, [adopt]);

  const loadOptions = useCallback(async () => {
    const token = ++optionsToken.current, captured = generation.current;
    try {
      const [config, catalog] = await Promise.all([commandBus.getRuntimeConfig(), commandBus.getModelCatalog()]);
      const identities = await Promise.all(Object.entries(config.providers).map(async ([id, connection]) => [id, { key: connectionKey(connection), id: await modelCatalogSourceId(connection) }] as const));
      if (!current(captured) || token !== optionsToken.current) return;
      const identity = Object.fromEntries(identities);
      setGroups(Object.entries(config.providers).map(([id, connection]) => ({ provider: id, models: (matchingCatalog(catalog.providers[id], connection, identity[id])?.models ?? []).map((model) => ({ id: model.id })) })));
      if (!routeEdited.current) setRoute(normalizeStardustConfig(config.stardust).workbench.drawing.defaultModel ?? emptyRoute);
    } catch (error) { if (current(captured) && token === optionsToken.current) setMessage(`绘图模型设置读取失败：${String(error)}`); }
  }, []);

  useEffect(() => {
    alive.current = true;
    const captured = ++generation.current;
    void refresh(); void loadOptions();
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      if (!current(captured)) return;
      if (jobsRef.current.some(isStardustDrawingActive)) { await refresh(); await readJob(); }
      if (current(captured)) timer = setTimeout(() => void poll(), 1000);
    };
    timer = setTimeout(() => void poll(), 1000);
    return () => { alive.current = false; ++generation.current; clearTimeout(timer); onBusyChange?.(false); };
  }, [refresh, loadOptions, readJob, onBusyChange]);

  const selected = jobs.find((job) => job.id === selectedId) ?? null;
  const readImage = useCallback(async () => {
    const job = jobsRef.current.find((item) => item.id === selectedRef.current);
    if (job?.status !== "completed") return;
    const token = ++imageToken.current, captured = generation.current;
    setImageLoading(true); setImageError(""); setImageUrl("");
    try {
      const result = await commandBus.getStardustDrawingImage(job.id);
      const url = await stardustDrawingImageUrl(result, job);
      if (current(captured) && token === imageToken.current && selectedRef.current === job.id) setImageUrl(url);
    } catch (error) { if (current(captured) && token === imageToken.current && selectedRef.current === job.id) setImageError(`图片读取失败：${String(error)}`); }
    finally { if (current(captured) && token === imageToken.current) setImageLoading(false); }
  }, []);
  useEffect(() => { if (selected?.status === "completed") void readImage(); }, [selectedId, selected?.status, selected?.revision, readImage]);
  useEffect(() => { if (selectedId) void readJob(); }, [selectedId, readJob]);

  const mutate = async (operation: () => Promise<void>) => {
    if (lock.current) return;
    lock.current = true; onBusyChange?.(true); setBusy(true); setMessage("");
    const captured = generation.current;
    try { await operation(); }
    catch (error) { if (current(captured)) setMessage(`绘图操作失败：${String(error)}。草稿和已保存任务已保留。`); }
    finally { lock.current = false; onBusyChange?.(false); if (current(captured)) setBusy(false); }
  };
  const start = () => mutate(async () => {
    const request = draft.current;
    if (!request.prompt.trim()) throw new Error("请填写绘图描述。");
    if (Array.from(request.prompt).length > 12000) throw new Error("绘图描述最多 12000 个字符。");
    if (!request.route.provider.trim() || !request.route.model.trim()) throw new Error("请明确选择绘图模型。");
    const options = { ...(request.size ? { size: request.size } : {}), ...(request.quality ? { quality: request.quality } : {}) };
    const captured = generation.current;
    const job = await commandBus.startStardustDrawing({ prompt: request.prompt, route: { ...request.route }, options });
    if (!current(captured)) return;
    if (!isStardustDrawingJob(job) || job.status !== "queued" || job.seq !== 0 || job.revision !== 1 || job.prompt !== request.prompt
      || job.route.provider !== request.route.provider || job.route.model !== request.route.model || (job.options.size ?? "") !== request.size || (job.options.quality ?? "") !== request.quality) throw new Error("绘图启动确认与提交内容不匹配，请重新读取任务列表。");
    adopt(job); select(job.id); setPrompt(""); setMessage("绘图任务已保存，可以切换工作区或关闭此工作区窗口（应用保持运行）。退出或重启应用会中断未完成的生成。");
  });
  const cancel = () => mutate(async () => {
    const id = selectedRef.current, captured = generation.current;
    if (!id) return;
    const job = await commandBus.cancelStardustDrawing(id);
    if (!current(captured)) return;
    if (job.id !== id || !isStardustDrawingJob(job) || isStardustDrawingActive(job)) throw new Error("取消确认无效，请重新读取任务。");
    adopt(job); setMessage(job.status === "completed" ? "任务已先完成，图片已保留。" : "任务已停止。");
  });
  const remove = () => mutate(async () => {
    const id = selectedRef.current, captured = generation.current;
    if (!id) return;
    const result = await commandBus.deleteStardustDrawing(id);
    if (!current(captured)) return;
    if (!result.success || !result.deleted) throw new Error("服务未确认删除，请重新读取后重试。");
    deleted.current.add(id); ++listToken.current; ++readToken.current;
    publish(jobsRef.current.filter((job) => job.id !== id)); select(jobsRef.current[0]?.id ?? ""); setMessage("已删除绘图任务与保存的图片。");
  });
  const retry = () => {
    if (lock.current || !selected) return;
    routeEdited.current = true; setPrompt(selected.prompt); setRoute({ ...selected.route }); setSize(selected.options.size ?? ""); setQuality(selected.options.quality ?? "");
    setMessage("原描述和选项已填入。点击生成图片会创建一个新任务。");
  };
  return { jobs, selected, selectedId, prompt, setPrompt, route, setRoute: (next: StardustDrawingRoute) => { routeEdited.current = true; setRoute(next); }, size, setSize, quality, setQuality,
    groups, loading, busy, message, imageUrl, imageError, imageLoading, select, refresh, readJob, loadOptions, readImage, start, cancel, remove, retry };
}
