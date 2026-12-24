import type {
  TheaterSession,
  TheaterSessionSummary,
  TheaterTurn,
} from "../../Service/theaterApi";

export const THEATER_READING_STATE_KEY = "elaina_theater_reading_state_v1";

export interface TheaterReadingMemory {
  lastSessionId?: string | null;
  lastCardId?: string | null;
  pageBySession: Record<string, number | null>;
}

export function loadTheaterReadingMemory(): TheaterReadingMemory {
  if (typeof window === "undefined") return { pageBySession: {} };
  try {
    const raw = window.localStorage.getItem(THEATER_READING_STATE_KEY);
    if (!raw) return { pageBySession: {} };
    const parsed = JSON.parse(raw) as Partial<TheaterReadingMemory>;
    return {
      lastSessionId: typeof parsed.lastSessionId === "string" ? parsed.lastSessionId : null,
      lastCardId: typeof parsed.lastCardId === "string" ? parsed.lastCardId : null,
      pageBySession:
        parsed.pageBySession && typeof parsed.pageBySession === "object"
          ? parsed.pageBySession
          : {},
    };
  } catch {
    return { pageBySession: {} };
  }
}

export function saveTheaterReadingMemory(
  updater: (prev: TheaterReadingMemory) => TheaterReadingMemory,
): void {
  if (typeof window === "undefined") return;
  try {
    const next = updater(loadTheaterReadingMemory());
    window.localStorage.setItem(THEATER_READING_STATE_KEY, JSON.stringify(next));
  } catch {
    // ignore storage quota failures
  }
}

export function formatRelativeTimeShort(iso?: string | null): string {
  if (!iso) return "";
  const ts = Date.parse(iso);
  if (!Number.isFinite(ts)) return "";
  const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSec < 60) return "刚刚";
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins}分钟前`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}小时前`;
  const days = Math.floor(hrs / 24);
  if (days < 30) return `${days}天前`;
  return new Date(ts).toLocaleDateString();
}

export function countStagePagesInSession(session: TheaterSession): number {
  let count = 0;
  for (const t of session.turns ?? []) {
    if (t.role === "stage" && t.beats.length > 0) count += 1;
  }
  return count;
}

export function restoreSavedPageIndex(session: TheaterSession): number | null {
  const mem = loadTheaterReadingMemory();
  const saved = mem.pageBySession[session.id];
  if (typeof saved !== "number" || !Number.isFinite(saved) || saved < 0) return null;
  const total = countStagePagesInSession(session);
  if (total <= 1 || saved >= total - 1) return null;
  return Math.floor(saved);
}

const SCENE_TAG_LABELS: Record<string, string> = {
  opening_scene: "旅途初章",
  inn: "旅店窗畔",
  parlor: "午后茶室",
  harbor: "雾港长堤",
  snowy_street: "初雪街巷",
  sakura_hill: "落樱山坡",
};

export function formatSceneLabel(sceneTag?: string | null, fallbackName?: string): string {
  const raw = sceneTag?.trim();
  if (!raw) return fallbackName ? `插画 · ${fallbackName}` : "旅途插画";
  const mapped = SCENE_TAG_LABELS[raw.toLowerCase()];
  if (mapped) return mapped;
  if (/^[a-z0-9_ -]+$/i.test(raw)) {
    return fallbackName ? `插画 · ${fallbackName}` : "旅途插画";
  }
  return raw;
}

export function toRomanNumeral(n: number): string {
  const map: [number, string][] = [
    [50, "L"],
    [40, "XL"],
    [10, "X"],
    [9, "IX"],
    [5, "V"],
    [4, "IV"],
    [1, "I"],
  ];
  let rem = Math.max(1, Math.min(99, n));
  let out = "";
  for (const [val, sym] of map) {
    while (rem >= val) {
      out += sym;
      rem -= val;
    }
  }
  return out;
}

export function upsertSessionSummaryLocal(
  prev: TheaterSessionSummary[],
  session: TheaterSession,
): TheaterSessionSummary[] {
  const existing = prev.find((s) => s.id === session.id);
  const firstStageBeat = session.turns.find((t) => t.role === "stage")?.beats?.[0]?.displayText;
  const openingPreview =
    existing?.openingPreview ??
    (firstStageBeat ? firstStageBeat.replace(/\s+/g, " ").trim().slice(0, 120) : null);
  const summary: TheaterSessionSummary = {
    id: session.id,
    title: session.title,
    cardId: session.cardId,
    greetingIndex: session.greetingIndex ?? existing?.greetingIndex ?? null,
    openingPreview,
    memoryScope: session.memoryScope,
    flowbackOptIn: session.flowbackOptIn,
    presetId: session.presetId ?? null,
    personaId: session.personaId ?? null,
    userNameOverride: session.userNameOverride ?? null,
    providerOverride: session.providerOverride ?? null,
    modelOverride: session.modelOverride ?? null,
    worldbookIds: session.worldbookIds,
    turnCount: session.turns.length,
    currentSceneTag: session.currentSceneTag ?? null,
    currentBackgroundPath: session.currentBackgroundPath ?? null,
    updatedAt: session.updatedAt,
  };
  const rest = prev.filter((s) => s.id !== session.id);
  return [summary, ...rest];
}

/** Sunlit watercolor parchment washes so Live2D integrates naturally into the left folio page. */
export function parchmentWashForMood(lighting?: string | null, bgmMood?: string | null): string {
  const key = `${lighting ?? ""} ${bgmMood ?? ""}`.toLowerCase();
  if (key.includes("snow") || key.includes("moon")) {
    return "radial-gradient(ellipse at 50% 34%, #F9F8F5 0%, #EAEAEF 56%, #DDDCE4 100%)";
  }
  if (key.includes("rain") || key.includes("night")) {
    return "radial-gradient(ellipse at 50% 34%, #F6F2EC 0%, #EAE2DC 56%, #DDD3CD 100%)";
  }
  if (key.includes("warm") || key.includes("fire") || key.includes("sunset") || key.includes("dusk")) {
    return "radial-gradient(ellipse at 50% 34%, #FDF9EE 0%, #F4E7CF 56%, #E8D5B5 100%)";
  }
  if (key.includes("forest") || key.includes("morning") || key.includes("sakura")) {
    return "radial-gradient(ellipse at 50% 34%, #FDF8F5 0%, #F3E6E2 56%, #E8D7D2 100%)";
  }
  return "radial-gradient(ellipse at 50% 34%, #FCF8EE 0%, #F2E8D5 58%, #E6D8BE 100%)";
}

export function cameraTransformClass(camera?: string | null): string {
  switch (camera) {
    case "close_up":
      return "scale-[1.06] translate-y-1.5";
    case "wide":
      return "scale-[0.94] -translate-y-1";
    case "shake":
      return "scale-[1.02]";
    case "focus_speaker":
    default:
      return "scale-100 translate-y-0";
  }
}

export interface StagePageEntry {
  stageTurn: TheaterTurn;
  userPrompt: string | null;
  pageNumber: number;
}
