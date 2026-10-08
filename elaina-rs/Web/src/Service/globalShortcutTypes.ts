export type GlobalShortcutState = "supported" | "degraded" | "unsupported" | "unknown";
export type GlobalShortcutRegistration = "registered" | "conflict" | "invalid" | "failed" | "unsupported";

export interface GlobalShortcutStatus {
  id: string;
  requested: string;
  active: string | null;
  state: GlobalShortcutState;
  registration: GlobalShortcutRegistration;
  message: string;
}

export interface GlobalShortcutSnapshot { shortcuts: GlobalShortcutStatus[] }

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const states: readonly string[] = ["supported", "degraded", "unsupported", "unknown"];
const registrations: readonly string[] = ["registered", "conflict", "invalid", "failed", "unsupported"];

/** Keep a missing or malformed native result out of the settings render path. */
export function parseGlobalShortcutSnapshot(value: unknown): GlobalShortcutSnapshot {
  if (!isRecord(value) || !Array.isArray(value.shortcuts)) throw new Error("快捷键状态格式无效。");
  const ids = new Set<string>();
  const shortcuts = value.shortcuts.map((row): GlobalShortcutStatus => {
    if (!isRecord(row) || typeof row.id !== "string" || !row.id.trim() || ids.has(row.id)
      || typeof row.requested !== "string" || (row.active !== null && typeof row.active !== "string")
      || typeof row.state !== "string" || !states.includes(row.state)
      || typeof row.registration !== "string" || !registrations.includes(row.registration)
      || typeof row.message !== "string") throw new Error("快捷键状态格式无效。");
    ids.add(row.id);
    return { id: row.id, requested: row.requested, active: row.active as string | null,
      state: row.state as GlobalShortcutState, registration: row.registration as GlobalShortcutRegistration, message: row.message };
  });
  return { shortcuts };
}
