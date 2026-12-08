import { useRef, useState } from "react";
import { createSettingsReadRegistry, requireSettingsSlices } from "./refreshSettingsSlices";
import {
  commandBus,
  type ProactiveModeId,
  type SchedulerJob,
  type SchedulerState,
} from "../commandBus";
import type { NoticeFn } from "./settingsControllerTypes";

interface UseSystemSettingsParams {
  showSystemNotice: NoticeFn;
}

export function useSystemSettings({
  showSystemNotice,
}: UseSystemSettingsParams) {
  const settingsReads = useRef(createSettingsReadRegistry()).current;
  const [schedulerJobs, setSchedulerJobs] = useState<SchedulerJob[]>([]);
  const [schedulerState, setSchedulerState] = useState<SchedulerState | null>(null);
  const [proactiveMode, setProactiveModeState] = useState<ProactiveModeId>("companion");

  const refreshSystem = async () => requireSettingsSlices([
    { name: "调度", refresh: () => settingsReads.read("调度", commandBus.getSchedulerState, (scheduler) => {
      setSchedulerState(scheduler);
      setSchedulerJobs(scheduler.jobs);
    }) },
    { name: "主动模式", refresh: () => settingsReads.read("主动模式", () => commandBus.getProactiveMode(), (res) => setProactiveModeState(res.mode)) },
  ]);

  const setProactiveMode = async (mode: ProactiveModeId) => {
    try {
      const res = await commandBus.setProactiveMode(mode);
      setProactiveModeState(res.mode);
      showSystemNotice(`主动模式已切换为 ${res.mode}。`, 2500);
    } catch (err) {
      showSystemNotice(`主动模式切换失败: ${err}`, 5000);
    }
  };

  const runSchedulerJob = async (id: string) => {
    try {
      await commandBus.runSchedulerJob(id);
      await refreshSystem();
      showSystemNotice("调度任务已投递到行动队列。", 3500);
    } catch (err) {
      showSystemNotice(`调度任务投递失败: ${err}`, 5000);
    }
  };

  const enableSchedulerJob = async (id: string) => {
    try {
      await commandBus.enableSchedulerJob(id);
      await refreshSystem();
      showSystemNotice("调度任务已启用。", 2500);
    } catch (err) {
      showSystemNotice(`启用调度任务失败: ${err}`, 5000);
    }
  };

  const disableSchedulerJob = async (id: string) => {
    try {
      await commandBus.disableSchedulerJob(id);
      await refreshSystem();
      showSystemNotice("调度任务已停用。", 2500);
    } catch (err) {
      showSystemNotice(`停用调度任务失败: ${err}`, 5000);
    }
  };

  const tickScheduler = async () => {
    try {
      const result = await commandBus.tickScheduler("all", 60);
      await refreshSystem();
      showSystemNotice(`调度 tick 完成，触发 ${result.triggered.length} 个任务。`, 3500);
    } catch (err) {
      showSystemNotice(`调度 tick 失败: ${err}`, 5000);
    }
  };

  return {
    schedulerJobs,
    schedulerState,
    proactiveMode,
    refreshSystem,
    setProactiveMode,
    runSchedulerJob,
    enableSchedulerJob,
    disableSchedulerJob,
    tickScheduler,
  };
}
