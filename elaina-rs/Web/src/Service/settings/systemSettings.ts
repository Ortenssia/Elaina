import { useState } from "react";
import {
  commandBus,
  type ActionPlan,
  type DiagnosticsBundle,
  type ProactiveModeId,
  type ProactiveOsSnapshot,
  type ReadinessGate,
  type SchedulerJob,
  type SchedulerState,
  type TaskRecord,
  type V3ReleaseGateSnapshot,
} from "../commandBus";
import type { NoticeFn } from "./settingsControllerTypes";

interface UseSystemSettingsParams {
  showSystemNotice: NoticeFn;
}

export function useSystemSettings({
  showSystemNotice,
}: UseSystemSettingsParams) {
  const [readinessGate, setReadinessGate] = useState<ReadinessGate | null>(null);
  const [tasks, setTasks] = useState<TaskRecord[]>([]);
  const [actionPlans, setActionPlans] = useState<ActionPlan[]>([]);
  const [schedulerJobs, setSchedulerJobs] = useState<SchedulerJob[]>([]);
  const [schedulerState, setSchedulerState] = useState<SchedulerState | null>(null);
  const [proactiveOs, setProactiveOs] = useState<ProactiveOsSnapshot | null>(null);
  const [diagnosticsBundle, setDiagnosticsBundle] = useState<DiagnosticsBundle | null>(null);
  const [v3ReleaseGate, setV3ReleaseGate] = useState<V3ReleaseGateSnapshot | null>(null);

  const refreshSystem = async () => {
    const [
      readinessData,
      taskData,
      actionPlanData,
      schedulerData,
      proactiveData,
      diagnosticsData,
      v3ReleaseData,
    ] = await Promise.all([
      commandBus.getReadinessGate(),
      commandBus.listTasks(),
      commandBus.listActionPlans(),
      commandBus.getSchedulerState(),
      commandBus.getProactiveOs(),
      commandBus.getDiagnosticsBundle(),
      commandBus.getV3ReleaseGate(),
    ]);
    setReadinessGate(readinessData);
    setTasks(taskData);
    setActionPlans(actionPlanData);
    setSchedulerState(schedulerData);
    setSchedulerJobs(schedulerData.jobs);
    setProactiveOs(proactiveData);
    setDiagnosticsBundle(diagnosticsData);
    setV3ReleaseGate(v3ReleaseData);
  };

  const setProactiveMode = async (mode: ProactiveModeId) => {
    try {
      const snapshot = await commandBus.setProactiveMode(mode);
      setProactiveOs(snapshot);
      showSystemNotice(`主动模式已切换为 ${mode}。`, 2500);
    } catch (err) {
      showSystemNotice(`主动模式切换失败: ${err}`, 5000);
    }
  };

  const writeDiagnosticsBundle = async () => {
    try {
      const result = await commandBus.writeDiagnosticsBundle();
      setDiagnosticsBundle(result.bundle);
      showSystemNotice(`诊断包已写入: ${result.path}`, 6000);
    } catch (err) {
      showSystemNotice(`诊断包导出失败: ${err}`, 6000);
    }
  };

  const writeV3ReleaseEvidence = async () => {
    try {
      const result = await commandBus.writeV3ReleaseEvidence();
      setV3ReleaseGate(result.snapshot);
      showSystemNotice(`v3 release evidence 已写入: ${result.path}`, 7000);
    } catch (err) {
      showSystemNotice(`v3 release evidence 写入失败: ${err}`, 7000);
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
    readinessGate,
    tasks,
    actionPlans,
    schedulerJobs,
    schedulerState,
    proactiveOs,
    diagnosticsBundle,
    v3ReleaseGate,
    refreshSystem,
    setProactiveMode,
    writeDiagnosticsBundle,
    writeV3ReleaseEvidence,
    runSchedulerJob,
    enableSchedulerJob,
    disableSchedulerJob,
    tickScheduler,
  };
}
