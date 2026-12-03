import { dispatchProtocolPayload } from "./commandBus";
import type { CompanionLifeState, HistoricalLifeState } from "./lifeState";

export type EntryKind = "item" | "memory" | "setting" | "place";
export interface HandbookDraft {
  id: string; kind: EntryKind; title: string; body: string; group: string;
  quantity: number; links: string[]; source_ref: string | null;
}
export interface HandbookEntry extends HandbookDraft {
  locked: boolean; archived: boolean; created_at: string; updated_at: string;
}
export interface HandbookSource { id: string; title: string; body: string; group: string; at: string; label: string; curated?: boolean }
/** An archived offline-travel story; fictional continuity, never an action log. */
export interface JourneyPage {
  id: string; scene: string; scene_label: string; last_observed_at: string; resumed_at: string;
  premise: string; beats: string[]; lingering_thought: string; archived_at: string; read_at: string | null;
  endpoint?: HistoricalLifeState | null;
}
export interface JourneyInbox { character_id: string; unread: JourneyPage[]; total: number }
export interface DrawingJob {
  request_id: string; entry_id: string; prompt: string; model: string;
  status: "running" | "finished" | "failed" | "interrupted";
  created_at: string; updated_at: string; error: string | null;
  drawing: { id: string; title?: string; image_path: string; record_path: string } | null;
}
export interface HandbookSnapshot {
  document: {
    version: number; character_id: string; revision: number; entries: HandbookEntry[];
    drawings: DrawingJob[]; journeys?: JourneyPage[];
    history: { at: string; actor: string; action: string; entry_id: string; before: HandbookEntry | null; after: HandbookEntry | null }[];
  };
  sources: HandbookSource[]; source_error: string | null; total_changes: number; image_model: string;
  life: { companion_state?: CompanionLifeState; energy: { level: number; label: string }; emotion: { mood: string }; needs: { hint: string; dominant?: string };
    time: { phase_description: string; phase?: string; local_hour?: number }; last_tick_at: string } | null;
}

export interface MonologueEntry {
  id: string;
  kind: "reflection" | "observation" | "desire" | "worry" | "curiosity" | "memory_trigger" | string;
  thought: string;
  created_at: string;
  trigger?: string;
}

export interface InternalMonologueSnapshot {
  total_entries: number;
  entries: MonologueEntry[];
}

export interface GrowthMarker {
  id: string;
  text: string;
  created_at: string;
}

export interface DiaryArtifact {
  id?: string;
  path?: string;
  title?: string;
  summary?: string;
  body?: string;
  content?: string;
  created_at?: string;
  modified?: string;
  date?: string;
}

export interface LifeNarrativeSnapshot {
  growth_markers: GrowthMarker[];
  reflection_summary: string | null;
  diaries: DiaryArtifact[];
}

export const readHandbook = () => dispatchProtocolPayload<HandbookSnapshot>("runtime.elaina", "settings_read", { scope: "lumos_handbook" });
export const readInternalMonologue = (limit = 16) =>
  dispatchProtocolPayload<InternalMonologueSnapshot>("runtime.elaina", "settings_read", { scope: "internal_monologue", limit });
export const readLifeNarrative = () =>
  dispatchProtocolPayload<LifeNarrativeSnapshot>("runtime.elaina", "settings_read", { scope: "life_narrative" });
export const editHandbook = (character_id: string, revision: number, entry: HandbookDraft) =>
  dispatchProtocolPayload<HandbookSnapshot>("runtime.elaina", "settings_write", { action: "save_handbook_entry", character_id, revision, entry });
export const flagHandbook = (character_id: string, revision: number, entry_id: string, flag: "locked" | "archived", value: boolean) =>
  dispatchProtocolPayload<HandbookSnapshot>("runtime.elaina", "settings_write", { action: "flag_handbook_entry", character_id, revision, entry_id, flag, value });
export const illustrateHandbook = (character_id: string, entry_id: string, prompt: string, request_id: string) =>
  dispatchProtocolPayload<DrawingJob>("runtime.elaina", "settings_write", { action: "illustrate_handbook", character_id, entry_id, prompt, request_id });

export const readJourneyInbox = () => dispatchProtocolPayload<JourneyInbox>("runtime.elaina", "settings_read", { scope: "lumos_journey_inbox" });
export const markJourneyRead = (character_id: string, journey_id: string) =>
  dispatchProtocolPayload<JourneyInbox>("runtime.elaina", "settings_write", { action: "mark_journey_read", character_id, journey_id });

export const journeyScenes = (page: JourneyPage) => [
  { label: "缘起", text: page.premise },
  ...page.beats.map((text, index) => ({ label: `第${index + 1}幕`, text })),
  { label: "余韵", text: page.lingering_thought },
];

/** Opens the handbook on a chapter from outside the companion stage. */
type HandbookRequest = { page?: string; journeyId?: string };
const handbookRequests = new Set<(request: HandbookRequest) => void>();
export const requestHandbook = (request: HandbookRequest) => handbookRequests.forEach(listener => listener(request));
export const onHandbookRequest = (listener: (request: HandbookRequest) => void) => {
  handbookRequests.add(listener);
  return () => { handbookRequests.delete(listener); };
};

/** Settings lives in a different WebView; module-local subscriptions cannot cross it. */
export const requestMainHandbook = async (request: HandbookRequest) => {
  const { emitTo } = await import("@tauri-apps/api/event");
  await emitTo("main", "lumos-handbook-request", request);
};

export const listenForMainHandbookRequests = async (listener: (request: HandbookRequest) => void) => {
  const { safeListen } = await import("./eventBus");
  return safeListen<HandbookRequest>("lumos-handbook-request", event => {
    const request = event.payload;
    if (!request || !["now", "journey", "item", "memory", "setting", "history", "collection"].includes(request.page ?? "")
      || (request.journeyId !== undefined && (typeof request.journeyId !== "string" || request.journeyId.length > 256))) return;
    listener(request);
  });
};

export const entryDraft = (entry: HandbookEntry): HandbookDraft => ({ id: entry.id, kind: entry.kind,
  title: entry.title, body: entry.body, group: entry.group, quantity: entry.quantity,
  links: [...entry.links], source_ref: entry.source_ref });
