// Legacy data import triggers for V6.0 migration.
//
// Provides functions to detect and import legacy game data from
// browser localStorage (`elaina_saved_game_session`), current
// room messages, and legacy character prompt data.
//
// All imports are additive and idempotent. Legacy source data
// is preserved after import.

import { dispatchProtocolPayload } from "./commandBus";

// ── Types ────────────────────────────────────────────────────────

export interface LegacyImportResult {
  instance_id: string;
  messages_imported: number;
  has_legacy_game_state: boolean;
  status: "legacy_imported" | "migration_pending" | "read_only_archive";
}

export interface LegacySnapshot {
  game_mode: string;
  room_messages: { sender: string; text: string; timestamp?: string }[];
  trpg_state?: unknown;
  werewolf_state?: unknown;
  saved_at?: string;
}

interface RawLegacySnapshot extends Partial<LegacySnapshot> {
  gameMode?: string;
  roomMessages?: LegacySnapshot["room_messages"];
  trpgState?: unknown;
  werewolfState?: unknown;
  savedAt?: string;
}

// ── Detection ────────────────────────────────────────────────────

const STORAGE_KEY = "elaina_saved_game_session";

/** Check if a legacy saved game exists in localStorage. */
export function hasLegacySavedGame(): boolean {
  try {
    return !!localStorage.getItem(STORAGE_KEY);
  } catch {
    return false;
  }
}

/** Read the legacy saved game from localStorage. */
export function readLegacySavedGame(): LegacySnapshot | null {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;

    const parsed = JSON.parse(raw) as RawLegacySnapshot;
    return {
      game_mode: parsed.game_mode ?? parsed.gameMode ?? "unknown",
      room_messages: parsed.room_messages ?? parsed.roomMessages ?? [],
      trpg_state: parsed.trpg_state ?? parsed.trpgState,
      werewolf_state: parsed.werewolf_state ?? parsed.werewolfState,
      saved_at: parsed.saved_at ?? parsed.savedAt,
    };
  } catch (e) {
    console.error("[LegacyImport] Failed to read saved game:", e);
    return null;
  }
}

// ── Import ───────────────────────────────────────────────────────

/** Import a legacy saved game session into the Stardust Activity store. */
export async function importLegacySavedGame(
  snapshot: LegacySnapshot,
): Promise<LegacyImportResult> {
  return dispatchProtocolPayload(
    "runtime.elaina",
    "settings_write",
    {
      action: "legacy_import_saved_game",
      snapshot,
    },
  ) as Promise<LegacyImportResult>;
}

// ── Legacy character prompt data ─────────────────────────────────

const CHARACTER_PROMPT_KEYS = [
  "agents",
  "character_prompts",
  "trpg_personality",
  "werewolf_personality",
];

/** Check if any legacy character prompt data exists. */
export function hasLegacyCharacterPrompts(): boolean {
  try {
    return CHARACTER_PROMPT_KEYS.some((key) => !!localStorage.getItem(key));
  } catch {
    return false;
  }
}

/** Import legacy character prompts (placeholder — real migration in V6.5+). */
export async function importLegacyCharacterPrompts(): Promise<{
  imported: number;
}> {
  // Currently a placeholder. Full SillyTavern compatibility is V6.5.
  return { imported: 0 };
}
