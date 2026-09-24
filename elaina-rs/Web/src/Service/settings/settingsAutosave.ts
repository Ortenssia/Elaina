import { budgetErrors } from "./budgetSettings";
import { mergeMainSettingsDraft, type RuntimeConfig } from "../tts";

export interface SettingsSaveState {
  phase: "loading" | "pending" | "saving" | "saved" | "invalid" | "error";
  message: string;
}
const equal = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const object = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);

/** Apply this editor's changes only; keep untouched fields from the latest read. */
export function mergeSettingsChanges(baseline: unknown, draft: unknown, latest: unknown): unknown {
  if (equal(baseline, draft)) return latest;
  if (!object(baseline) || !object(draft)) return structuredClone(draft);
  const result = { ...(object(latest) ? latest : {}) };
  for (const key of new Set([...Object.keys(baseline), ...Object.keys(draft)])) {
    if (!Object.prototype.hasOwnProperty.call(draft, key)) { delete result[key]; continue; }
    if (!Object.prototype.hasOwnProperty.call(baseline, key)) { Object.defineProperty(result, key, { value: structuredClone(draft[key]), enumerable: true, writable: true, configurable: true }); continue; }
    if (!equal(baseline[key], draft[key])) Object.defineProperty(result, key, {
      value: mergeSettingsChanges(baseline[key], draft[key], result[key]), enumerable: true, writable: true, configurable: true,
    });
  }
  return result;
}

/** One serialized writer per settings window. Never replace a newer UI draft. */
export class SettingsAutosave {
  private baseline: RuntimeConfig | null = null;
  private draft: RuntimeConfig | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private flight: Promise<boolean> | null = null;
  constructor(private readonly io: {
    read: () => Promise<RuntimeConfig>;
    write: (config: RuntimeConfig) => Promise<void>;
    status: (state: SettingsSaveState) => void;
  }, private readonly delay = 500) {}

  observe(config: RuntimeConfig, automatic = true) {
    this.draft = structuredClone(config);
    clearTimeout(this.timer);
    if (!this.baseline) this.baseline = structuredClone(config); // hydration is not an edit
    if (equal(this.baseline, this.draft)) {
      if (!this.flight) this.io.status({ phase: "saved", message: "修改后自动保存" });
      return;
    }
    const error = budgetErrors(config)[0];
    if (error) { this.io.status({ phase: "invalid", message: `未保存：${error}` }); return; }
    this.io.status({ phase: "pending", message: "等待自动保存…" });
    if (automatic) this.timer = setTimeout(() => { void this.flush(); }, this.delay);
  }

  flush(): Promise<boolean> {
    clearTimeout(this.timer);
    if (this.flight) return this.flight;
    const task = this.drain();
    this.flight = task;
    void task.finally(() => { if (this.flight === task) this.flight = null; });
    return task;
  }

  private async drain(): Promise<boolean> {
    while (this.draft && this.baseline && !equal(this.draft, this.baseline)) {
      const snapshot = structuredClone(this.draft);
      const error = budgetErrors(snapshot)[0];
      if (error) { this.io.status({ phase: "invalid", message: `未保存：${error}` }); return false; }
      this.io.status({ phase: "saving", message: "正在自动保存…" });
      try {
        const latest = await this.io.read();
        const changed = mergeSettingsChanges(this.baseline, snapshot, latest) as RuntimeConfig;
        const mergedError = budgetErrors(changed)[0];
        if (mergedError) { this.io.status({ phase: "invalid", message: `未保存：${mergedError}` }); return false; }
        const config = mergeMainSettingsDraft(changed, latest);
        await this.io.write(config);
        this.baseline = snapshot;
      } catch {
        this.io.status({ phase: "error", message: "自动保存失败，修改仍保留。请重试。" });
        return false;
      }
    }
    this.io.status({ phase: "saved", message: "已自动保存" });
    return true;
  }

  cancelTimer() { clearTimeout(this.timer); }
}
