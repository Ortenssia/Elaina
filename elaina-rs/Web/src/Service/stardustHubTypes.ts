import type { ObjectEventEnvelope } from "./objectEvents";

/** Coding Hub wire types (`settings_read` scopes `stardust_hub_*`). */

export type HubTaskStatus = "queued" | "running" | "needs_input" | "review" | "stopped" | "failed" | "done" | "discarded";
export type HubRunStatus = "queued" | "starting" | "running" | "waiting" | "settled" | "failed" | "cancelled" | "interrupted";
type HubInboxStatus = "pending" | "answered" | "expired" | "delivery_failed";
export type HubToolOutcome = "succeeded" | "failed" | "denied" | "unknown";
export type HubWorkerHealth = "supported" | "degraded" | "unsupported";
export type HubWorkerSource = "managed" | "system" | "executable";
export type HubLogin = "own" | "provider";

export interface HubTaskDraft { title: string; goal: string; repository: string; baseRef: string; acceptance: string[] }
interface HubMerge { runId: string; commit: string; mergedAt: string }
export interface HubTask extends HubTaskDraft {
  id: string; revision: number; closed: "done" | "discarded" | null; merged: HubMerge | null; createdAt: string; updatedAt: string;
}
interface HubWorktree { path: string; branch: string; baseCommit: string }
interface HubAcceptanceResult { command: string; exitCode: number | null; output: string; durationMs: number }
interface HubRunResult {
  summary: string;
  diff: { files: number; insertions: number; deletions: number } | null;
  acceptance: HubAcceptanceResult[];
}
export interface HubRun {
  id: string; taskId: string; attempt: number; pluginId: string; resumeOf: string | null; status: HubRunStatus;
  revision: number; seq: number; worktree: HubWorktree | null; nativeSessionId: string | null; processGeneration: string | null;
  currentTurnId: string | null; result: HubRunResult | null; error: string | null; logBytes: number; truncated: boolean;
  createdAt: string; updatedAt: string; endedAt: string | null;
}
export interface HubTaskOverview { task: HubTask; status: HubTaskStatus; latestRun: HubRun | null }

type HubRunEventKind =
  | { kind: "prompt"; text: string }
  | { kind: "text"; text: string }
  | { kind: "tool_start"; callId: string; tool: string; input: string }
  | { kind: "tool_end"; callId: string; outcome: HubToolOutcome; output: string }
  | { kind: "inbox"; itemId: string; itemKind: "permission" | "question" }
  | { kind: "settled"; stopReason: string | null }
  | { kind: "error"; message: string }
  | { kind: "exit"; code: number | null; message: string }
  | { kind: "truncated" };
export interface HubRunEvent { seq: number; turnId: string | null; event: HubRunEventKind; createdAt: string }

interface HubInboxOption { id: string; name: string; kind: string }
export interface HubInboxItem {
  id: string; taskId: string; runId: string; turnId: string; processGeneration: string; requestId: string | number;
  kind: "permission" | "question"; request: { title: string; detail: string; options: HubInboxOption[]; allowText: boolean };
  status: HubInboxStatus; revision: number; answer: { optionId: string | null; text: string | null } | null;
  createdAt: string; settledAt: string | null;
}
export interface HubTaskDetail { overview: HubTaskOverview; runs: HubRun[]; inbox: HubInboxItem[]; liveRuns: string[]; checkingRuns: string[] }
export type HubMergeReport =
  | { outcome: "merged"; commit: string; task: HubTaskOverview }
  | { outcome: "conflicts"; files: string[] }
  | { outcome: "nothing_to_merge" };

interface HubWorkerSetting { id: "model" | "reasoning"; name: string; choices: string[] }
export interface HubWorkerManifest {
  protocol: "pi_rpc" | "acp"; args: string[];
  install: { package: string; version: string; integrity: string; entry: string; node: string[] } | null;
  detect: { command: string; package: string | null; versionArgs: string[]; tested: string } | null;
  executable: string | null;
  login: {
    preferred: HubLogin; own: boolean;
    provider: { kind: "pi_models"; apis: string[] } | { kind: "environment"; apis: string[]; keyVariable: string; baseUrlVariable: string | null; modelVariable: string | null } | null;
  };
  settings: HubWorkerSetting[];
}
export interface HubWorkerChoice { enabled: boolean; login: HubLogin; route: { provider: string; model: string } | null; settings: Record<string, string> }
export interface HubWorker {
  id: string; name: string; preset: boolean; manifest: HubWorkerManifest; revision: number | null; choice: HubWorkerChoice;
  installation: { version: string; directory: string; installedAt: string } | null;
  probe: { health: HubWorkerHealth; source: HubWorkerSource | null; version: string | null; detail: string | null; resume: boolean | null; checkedAt: string } | null;
  installing: boolean;
}

export const hubTaskStatusLabels: Record<HubTaskStatus, string> = {
  queued: "排队中", running: "进行中", needs_input: "等你回答", review: "待审阅", stopped: "已停止", failed: "失败", done: "已合并", discarded: "已放弃",
};
export const hubRunStatusLabels: Record<HubRunStatus, string> = {
  queued: "排队中", starting: "正在启动", running: "进行中", waiting: "等你回答", settled: "本轮完成", failed: "失败", cancelled: "已停止", interrupted: "已中断",
};
export const hubHealthLabels: Record<HubWorkerHealth, string> = { supported: "已测试", degraded: "未经测试", unsupported: "不可用" };
export const hubSourceLabels: Record<HubWorkerSource, string> = { managed: "托管安装", system: "系统命令", executable: "自定义程序" };
export const hubToolOutcomeLabels: Record<HubToolOutcome, string> = { succeeded: "完成", failed: "失败", denied: "被拒绝", unknown: "结果未知" };

export const isHubRunActive = (run: HubRun) => run.status === "queued" || run.status === "starting" || run.status === "running" || run.status === "waiting";
export const isHubTaskOpen = (task: HubTask) => task.closed === null;

/** A Coding Hub event from the backend. */
export type HubEvent =
  | { type: "task"; task: HubTaskOverview }
  | { type: "run"; run: HubRun }
  | { type: "events"; runId: string; events: HubRunEvent[] }
  | { type: "text"; runId: string; seq: number; turnId: string | null; delta: string; length: number }
  | { type: "inbox"; item: HubInboxItem }
  | { type: "worker"; worker: HubWorker };

const record = (value: unknown): value is Record<string, unknown> => !!value && typeof value === "object" && !Array.isArray(value);
const text = (value: unknown): value is string => typeof value === "string" && value.length > 0;

export function parseHubEvent(envelope: ObjectEventEnvelope): HubEvent | null {
  const value = envelope.payload;
  if (envelope.source !== "service.stardust.hub" || envelope.target !== "ui.frontend" || !record(value)
    || value.owner !== "stardust" || value.workspace !== "hub") return null;
  switch (value.event) {
    case "hub_task": return record(value.task) && record(value.task.task) && text(value.task.task.id) ? { type: "task", task: value.task as unknown as HubTaskOverview } : null;
    case "hub_run": return record(value.run) && text(value.run.id) && Number.isSafeInteger(value.run.revision) ? { type: "run", run: value.run as unknown as HubRun } : null;
    case "hub_run_event": return text(value.runId) && Array.isArray(value.events) && value.events.every((event) => record(event) && Number.isSafeInteger(event.seq) && record(event.event))
      ? { type: "events", runId: value.runId, events: value.events as HubRunEvent[] } : null;
    case "hub_run_text": return text(value.runId) && Number.isSafeInteger(value.seq) && typeof value.delta === "string" && Number.isSafeInteger(value.length)
      && (value.turnId === null || typeof value.turnId === "string")
      ? { type: "text", runId: value.runId, seq: Number(value.seq), turnId: value.turnId as string | null, delta: value.delta, length: Number(value.length) } : null;
    case "hub_inbox": return record(value.item) && text(value.item.id) && text(value.item.runId) ? { type: "inbox", item: value.item as unknown as HubInboxItem } : null;
    case "hub_worker": return record(value.worker) && text(value.worker.id) ? { type: "worker", worker: value.worker as unknown as HubWorker } : null;
    default: return null;
  }
}

/** Events of one run, merged by sequence; a text delta grows its row. */
export function mergeHubEvents(current: HubRunEvent[], incoming: HubRunEvent[]): HubRunEvent[] {
  if (!incoming.length) return current;
  const bySeq = new Map(current.map((event) => [event.seq, event]));
  for (const event of incoming) bySeq.set(event.seq, event);
  return [...bySeq.values()].sort((a, b) => a.seq - b.seq);
}

/**
 * Applies a text delta whose row ends `length` UTF-16 units long. Returns
 * `null` when the delta does not line up with what is shown, so the
 * transcript must be read again.
 */
export function appendHubText(current: HubRunEvent[], seq: number, turnId: string | null, delta: string, length: number): HubRunEvent[] | null {
  const at = current.findIndex((event) => event.seq === seq);
  if (at < 0) {
    return delta.length === length
      ? mergeHubEvents(current, [{ seq, turnId, event: { kind: "text", text: delta }, createdAt: new Date().toISOString() }])
      : null;
  }
  const row = current[at];
  if (row.event.kind !== "text") return null;
  if (row.event.text.length >= length) return current;
  if (row.event.text.length + delta.length !== length) return null;
  const next = [...current];
  next[at] = { ...row, event: { kind: "text", text: row.event.text + delta } };
  return next;
}

/** Keeps the newer of two copies of a run. */
export const newerRun = (known: HubRun | undefined, next: HubRun) => !known || known.revision <= next.revision ? next : known;
