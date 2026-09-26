import { dispatchProtocolPayload } from "./commandBus";

export type EntryKind = "item" | "memory" | "setting" | "place";
export interface HandbookDraft {
  id: string; kind: EntryKind; title: string; body: string; group: string;
  quantity: number; links: string[]; source_ref: string | null;
}
export interface HandbookEntry extends HandbookDraft {
  locked: boolean; archived: boolean; created_at: string; updated_at: string;
}
export interface HandbookSource { id: string; title: string; body: string; group: string; at: string; label: string }
export interface DrawingJob {
  request_id: string; entry_id: string; prompt: string; model: string;
  status: "running" | "finished" | "failed" | "interrupted";
  created_at: string; updated_at: string; error: string | null;
  drawing: { id: string; title?: string; image_path: string; record_path: string } | null;
}
export interface HandbookSnapshot {
  document: {
    version: number; character_id: string; revision: number; entries: HandbookEntry[];
    drawings: DrawingJob[];
    history: { at: string; actor: string; action: string; entry_id: string; before: HandbookEntry | null; after: HandbookEntry | null }[];
  };
  sources: HandbookSource[]; source_error: string | null; total_changes: number; image_model: string;
  life: { energy: { level: number; label: string }; emotion: { mood: string }; needs: { hint: string };
    time: { phase_description: string }; last_tick_at: string } | null;
}

export const readHandbook = () => dispatchProtocolPayload<HandbookSnapshot>("runtime.elaina", "settings_read", { scope: "lumos_handbook" });
export const editHandbook = (character_id: string, revision: number, entry: HandbookDraft) =>
  dispatchProtocolPayload<HandbookSnapshot>("runtime.elaina", "settings_write", { action: "save_handbook_entry", character_id, revision, entry });
export const flagHandbook = (character_id: string, revision: number, entry_id: string, flag: "locked" | "archived", value: boolean) =>
  dispatchProtocolPayload<HandbookSnapshot>("runtime.elaina", "settings_write", { action: "flag_handbook_entry", character_id, revision, entry_id, flag, value });
export const illustrateHandbook = (character_id: string, entry_id: string, prompt: string, request_id: string) =>
  dispatchProtocolPayload<DrawingJob>("runtime.elaina", "settings_write", { action: "illustrate_handbook", character_id, entry_id, prompt, request_id });

export const entryDraft = (entry: HandbookEntry): HandbookDraft => ({ id: entry.id, kind: entry.kind,
  title: entry.title, body: entry.body, group: entry.group, quantity: entry.quantity,
  links: [...entry.links], source_ref: entry.source_ref });
