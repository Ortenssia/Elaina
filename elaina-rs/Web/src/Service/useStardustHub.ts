import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { listenObjectEvents } from "./eventBus";
import { connectionKey, matchingCatalog, modelCatalogSourceId } from "./settings/modelCatalogState";
import type { ModelChoiceGroup } from "./settings/modelRoutePolicy";
import {
  appendHubText, mergeHubEvents, newerRun, parseHubEvent,
  type HubInboxItem, type HubMergeReport, type HubRun, type HubRunEvent, type HubTask, type HubTaskDetail,
  type HubTaskDraft, type HubTaskOverview, type HubWorker, type HubWorkerChoice, type HubWorkerManifest,
} from "./stardustHubTypes";

const EVENT_PAGE = 500;
const byRecent = (tasks: HubTaskOverview[]) =>
  [...tasks].sort((a, b) => b.task.updatedAt.localeCompare(a.task.updatedAt) || a.task.id.localeCompare(b.task.id));
const upsert = <T extends { id: string }>(rows: T[], row: T) => rows.some((item) => item.id === row.id)
  ? rows.map((item) => item.id === row.id ? row : item) : [...rows, row];

/** The Coding Hub: tasks, the selected task's runs, transcript and inbox, and the worker plugins. */
export function useStardustHub(onBusyChange?: (busy: boolean) => void) {
  const [tasks, setTasks] = useState<HubTaskOverview[]>([]);
  const [detail, setDetail] = useState<HubTaskDetail | null>(null);
  const [runId, setRunId] = useState<string | null>(null);
  const [events, setEvents] = useState<HubRunEvent[]>([]);
  const [inbox, setInbox] = useState<HubInboxItem[]>([]);
  const [workers, setWorkers] = useState<HubWorker[]>([]);
  const [groups, setGroups] = useState<ModelChoiceGroup[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [mergeReport, setMergeReport] = useState<HubMergeReport | null>(null);
  const alive = useRef(true), lock = useRef(false);
  const selectedTask = useRef<string | null>(null), selectedRun = useRef<string | null>(null);
  const eventsRef = useRef<HubRunEvent[]>([]), detailTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const reads = useRef({ detail: 0, events: 0 });

  const publishEvents = (next: HubRunEvent[]) => { eventsRef.current = next; setEvents(next); };
  const fail = (what: string, error: unknown) => { if (alive.current) setMessage(`${what}：${String(error)}`); };

  const readTasks = useCallback(async () => {
    try {
      const list = await commandBus.getStardustHubTasks();
      if (alive.current) setTasks(byRecent(list));
    } catch (error) { fail("任务读取失败", error); }
  }, []);
  const readInbox = useCallback(async () => {
    try {
      const list = await commandBus.getStardustHubInbox();
      if (alive.current) setInbox(list);
    } catch (error) { fail("收件箱读取失败", error); }
  }, []);
  const readWorkers = useCallback(async () => {
    try {
      const list = await commandBus.getStardustHubWorkers();
      if (alive.current) setWorkers(list);
    } catch (error) { fail("编码插件读取失败", error); }
  }, []);
  const loadOptions = useCallback(async () => {
    try {
      const [config, models] = await Promise.all([commandBus.getRuntimeConfig(), commandBus.getModelCatalog()]);
      const identities = await Promise.all(Object.entries(config.providers).map(async ([id, connection]) =>
        [id, { key: connectionKey(connection), id: await modelCatalogSourceId(connection) }] as const));
      if (!alive.current) return;
      const identity = Object.fromEntries(identities);
      setGroups(Object.entries(config.providers).map(([id, connection]) => ({
        provider: id,
        models: (matchingCatalog(models.providers[id], connection, identity[id])?.models ?? []).map((model) => ({ id: model.id })),
      })));
    } catch (error) { fail("模型列表读取失败", error); }
  }, []);

  const readEvents = useCallback(async (id: string) => {
    const token = ++reads.current.events;
    try {
      let after = 0, all: HubRunEvent[] = [];
      for (;;) {
        const page = await commandBus.getStardustHubRunEvents(id, after, EVENT_PAGE);
        all = mergeHubEvents(all, page);
        if (page.length < EVENT_PAGE) break;
        after = page[page.length - 1].seq;
      }
      if (alive.current && token === reads.current.events && selectedRun.current === id) publishEvents(all);
    } catch (error) { fail("运行记录读取失败", error); }
  }, []);
  const chooseRun = useCallback((id: string | null) => {
    selectedRun.current = id;
    setRunId(id);
    publishEvents([]);
    if (id) void readEvents(id);
  }, [readEvents]);
  const readDetail = useCallback(async (taskId: string) => {
    const token = ++reads.current.detail;
    try {
      const next = await commandBus.getStardustHubTask(taskId);
      if (!alive.current || token !== reads.current.detail || selectedTask.current !== taskId) return;
      setDetail(next);
      setTasks((previous) => byRecent([...previous.filter((row) => row.task.id !== taskId), next.overview]));
      const keep = next.runs.some((run) => run.id === selectedRun.current);
      if (!keep) chooseRun(next.runs.length ? next.runs[next.runs.length - 1].id : null);
    } catch (error) { fail("任务读取失败", error); }
  }, [chooseRun]);
  const scheduleDetail = useCallback(() => {
    if (detailTimer.current) clearTimeout(detailTimer.current);
    detailTimer.current = setTimeout(() => {
      detailTimer.current = null;
      if (selectedTask.current) void readDetail(selectedTask.current);
    }, 150);
  }, [readDetail]);

  const selectTask = useCallback((taskId: string | null) => {
    selectedTask.current = taskId;
    setDetail(null);
    setMergeReport(null);
    chooseRun(null);
    if (taskId) void readDetail(taskId);
  }, [chooseRun, readDetail]);

  useEffect(() => {
    alive.current = true;
    let disposed = false, unlisten: (() => void) | undefined;
    void listenObjectEvents((envelope) => {
      const event = parseHubEvent(envelope);
      if (!event || disposed) return;
      switch (event.type) {
        case "task":
          setTasks((previous) => byRecent([...previous.filter((row) => row.task.id !== event.task.task.id), event.task]));
          setDetail((current) => current && current.overview.task.id === event.task.task.id ? { ...current, overview: event.task } : current);
          if (selectedTask.current === event.task.task.id) scheduleDetail();
          break;
        case "run":
          setDetail((current) => {
            if (!current || current.overview.task.id !== event.run.taskId) return current;
            const known = current.runs.find((run) => run.id === event.run.id);
            const run = newerRun(known, event.run);
            if (run === known) return current;
            const runs = known ? current.runs.map((row) => row.id === run.id ? run : row) : [...current.runs, run];
            return { ...current, runs: runs.sort((a, b) => a.attempt - b.attempt) };
          });
          if (selectedTask.current === event.run.taskId && !selectedRun.current) chooseRun(event.run.id);
          break;
        case "events":
          if (selectedRun.current === event.runId) publishEvents(mergeHubEvents(eventsRef.current, event.events));
          break;
        case "text":
          if (selectedRun.current === event.runId) {
            const next = appendHubText(eventsRef.current, event.seq, event.turnId, event.delta, event.length);
            if (next) publishEvents(next);
            else void readEvents(event.runId);
          }
          break;
        case "inbox":
          setInbox((previous) => event.item.status === "pending"
            ? upsert(previous, event.item) : previous.filter((item) => item.id !== event.item.id));
          setDetail((current) => current && current.overview.task.id === event.item.taskId
            ? { ...current, inbox: upsert(current.inbox, event.item) } : current);
          break;
        case "worker":
          setWorkers((previous) => upsert(previous, event.worker));
          break;
      }
    }).then((cleanup) => { if (disposed) cleanup(); else unlisten = cleanup; })
      .catch((error) => fail("实时更新连接失败", error));
    void Promise.all([readTasks(), readInbox(), readWorkers(), loadOptions()]).finally(() => { if (!disposed) setLoading(false); });
    return () => {
      disposed = true;
      alive.current = false;
      if (detailTimer.current) clearTimeout(detailTimer.current);
      unlisten?.();
    };
  }, [chooseRun, loadOptions, readEvents, readInbox, readTasks, readWorkers, scheduleDetail]);

  useEffect(() => { onBusyChange?.(busy); }, [busy, onBusyChange]);
  useEffect(() => () => onBusyChange?.(false), [onBusyChange]);

  /** Runs one change at a time and reports its outcome. */
  const perform = async <T,>(action: () => Promise<T>, done: string): Promise<T | null> => {
    if (lock.current) return null;
    lock.current = true;
    setBusy(true);
    setMessage("");
    try {
      const result = await action();
      if (alive.current) setMessage(done);
      return result;
    } catch (error) {
      if (alive.current) setMessage(String(error));
      return null;
    } finally {
      lock.current = false;
      if (alive.current) setBusy(false);
    }
  };
  const refreshSelected = () => { if (selectedTask.current) void readDetail(selectedTask.current); };

  return {
    tasks, detail, runId, events, inbox, workers, groups, loading, busy, message, mergeReport,
    selectTask, selectRun: chooseRun, readTasks, readWorkers, loadOptions,
    createTask: async (draft: HubTaskDraft, pluginId: string) => {
      const created = await perform(() => commandBus.createStardustHubTask(draft), "任务已创建。");
      if (!created) return false;
      setTasks((previous) => byRecent([...previous.filter((row) => row.task.id !== created.task.id), created]));
      selectTask(created.task.id);
      const started = await perform(() => commandBus.startStardustHubRun(created.task.id, pluginId, null), "任务已开始，正在等待编码插件。");
      refreshSelected();
      return started !== null;
    },
    startRun: async (task: HubTask, pluginId: string, resumeOf: string | null) => {
      const run = await perform(() => commandBus.startStardustHubRun(task.id, pluginId, resumeOf), resumeOf ? "正在续接原生会话。" : "已开始新的运行。");
      if (run) chooseRun(run.id);
      refreshSelected();
    },
    cancelRun: async (run: HubRun) => {
      await perform(() => commandBus.cancelStardustHubRun(run.id, run.revision), "运行已停止。");
      refreshSelected();
    },
    promptRun: async (run: HubRun, text: string) =>
      (await perform(() => commandBus.promptStardustHubRun(run.id, run.revision, text), "已发送。")) !== null,
    checkRun: async (run: HubRun) => { await perform(() => commandBus.checkStardustHubRun(run.id), "正在重新检查。"); },
    answer: async (item: HubInboxItem, optionId: string) => {
      await perform(() => commandBus.answerStardustHubInbox(item.id, item.revision, optionId), "已回答。");
    },
    merge: async (task: HubTask, run: HubRun) => {
      setMergeReport(null);
      const report = await perform(() => commandBus.mergeStardustHubTask(task.id, task.revision, run.id), "合并已完成。");
      if (report) {
        setMergeReport(report);
        if (report.outcome !== "merged") setMessage(report.outcome === "conflicts" ? "合并有冲突，基础分支没有改动。" : "没有需要合并的改动。");
      }
      refreshSelected();
    },
    discard: async (task: HubTask) => {
      await perform(() => commandBus.discardStardustHubTask(task.id, task.revision), "任务已放弃，工作区已删除。");
      refreshSelected();
    },
    deleteTask: async (task: HubTask) => {
      const deleted = await perform(() => commandBus.deleteStardustHubTask(task.id, task.revision), "任务记录已删除。");
      if (deleted) {
        setTasks((previous) => previous.filter((row) => row.task.id !== task.id));
        selectTask(null);
      }
    },
    saveWorker: async (worker: HubWorker, choice: HubWorkerChoice) => {
      const saved = await perform(() => commandBus.saveStardustHubWorker(worker.id, worker.revision, choice), "插件设置已保存。");
      if (saved) setWorkers((previous) => upsert(previous, saved));
      return saved !== null;
    },
    saveCustomWorker: async (id: string, worker: HubWorker | null, custom: { name: string; manifest: HubWorkerManifest }, choice: HubWorkerChoice) => {
      const saved = await perform(() => commandBus.saveStardustHubCustomWorker(id, worker?.revision ?? null, custom, choice), "自定义插件已保存。");
      if (saved) setWorkers((previous) => upsert(previous, saved));
      return saved !== null;
    },
    deleteWorker: async (worker: HubWorker) => {
      if (worker.revision === null) return;
      const deleted = await perform(() => commandBus.deleteStardustHubWorker(worker.id, worker.revision!), worker.preset ? "插件设置已重置。" : "自定义插件已删除。");
      if (deleted) await readWorkers();
    },
    installWorker: async (worker: HubWorker) => {
      const view = await perform(() => commandBus.installStardustHubWorker(worker.id), "正在安装固定版本，完成后会自动检查。");
      if (view) setWorkers((previous) => upsert(previous, view));
    },
    uninstallWorker: async (worker: HubWorker) => {
      const view = await perform(() => commandBus.uninstallStardustHubWorker(worker.id), "托管安装已移除。");
      if (view) setWorkers((previous) => upsert(previous, view));
    },
    probeWorker: async (worker: HubWorker) => {
      const view = await perform(() => commandBus.probeStardustHubWorker(worker.id), "检查完成。");
      if (view) setWorkers((previous) => upsert(previous, view));
    },
  };
}

export type StardustHub = ReturnType<typeof useStardustHub>;
