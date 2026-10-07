import type { ObjectEventEnvelope } from "./objectEvents";

/** A moment of one Coding Hub run that the companion announces (`hub_notice`). */
export type HubNotice = { taskId: string; taskTitle: string; runId: string; attempt: number } & (
  | { kind: "needs_input"; request: string }
  | { kind: "review"; checked: boolean; files: number | null; passed: number; failed: number }
  | { kind: "failed"; error: string }
);

const record = (value: unknown): value is Record<string, unknown> => !!value && typeof value === "object" && !Array.isArray(value);
const text = (value: unknown): value is string => typeof value === "string" && value.length > 0;
const count = (value: unknown): value is number => Number.isSafeInteger(value) && Number(value) >= 0;

export function parseHubNotice(envelope: ObjectEventEnvelope): HubNotice | null {
  const value = envelope.payload;
  if (envelope.source !== "service.stardust.hub" || !record(value) || value.owner !== "stardust" || value.workspace !== "hub"
    || value.event !== "hub_notice" || !record(value.notice)) return null;
  const notice = value.notice;
  if (!text(notice.taskId) || typeof notice.taskTitle !== "string" || !text(notice.runId) || !count(notice.attempt)) return null;
  const base = { taskId: notice.taskId, taskTitle: notice.taskTitle, runId: notice.runId, attempt: notice.attempt };
  switch (notice.kind) {
    case "needs_input": return typeof notice.request === "string" ? { ...base, kind: "needs_input", request: notice.request } : null;
    case "review": return typeof notice.checked === "boolean" && (notice.files === null || count(notice.files)) && count(notice.passed) && count(notice.failed)
      ? { ...base, kind: "review", checked: notice.checked, files: notice.files as number | null, passed: notice.passed, failed: notice.failed } : null;
    case "failed": return typeof notice.error === "string" ? { ...base, kind: "failed", error: notice.error } : null;
    default: return null;
  }
}

const clip = (value: string, chars: number) => {
  const flat = [...value.replace(/\s+/g, " ").trim()];
  return flat.length > chars ? `${flat.slice(0, chars).join("")}…` : flat.join("");
};

/** The companion's words for a notice. */
export function hubNoticeText(notice: HubNotice): string {
  const task = `编码任务「${clip(notice.taskTitle, 40)}」`;
  switch (notice.kind) {
    case "needs_input": return `${task}在等你回答：${clip(notice.request, 60)}`;
    case "review": {
      if (!notice.checked) return `${task}的这一轮完成了，但检查没有完成，请到编码中枢看看。`;
      const total = notice.passed + notice.failed;
      const files = notice.files === null ? "" : notice.files === 0 ? "，没有改动文件" : `，改动了 ${notice.files} 个文件`;
      const checks = total === 0 ? "" : notice.failed === 0 ? `，验收 ${total} 项全部通过` : `，验收有 ${notice.failed}/${total} 项没有通过`;
      return `${task}的这一轮完成了${files}${checks}，等你审阅。`;
    }
    case "failed": return `${task}的运行失败了：${clip(notice.error, 80)}`;
  }
}

/** Shows texts one at a time, each for `durationMs`; at most `limit` wait, the oldest dropped first. */
export function createNoticeQueue(show: (text: string, durationMs: number) => void, durationMs = 9000, limit = 5) {
  const waiting: string[] = [];
  let timer: ReturnType<typeof setTimeout> | null = null;
  const next = () => {
    const text = waiting.shift();
    if (text === undefined) { timer = null; return; }
    show(text, durationMs);
    timer = setTimeout(next, durationMs);
  };
  return {
    push(text: string) {
      waiting.push(text);
      if (waiting.length > limit) waiting.shift();
      if (timer === null) next();
    },
    dispose() {
      if (timer !== null) clearTimeout(timer);
      timer = null;
      waiting.length = 0;
    },
  };
}
