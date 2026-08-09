import type { ClearMemoryPayload } from "./commandBus";

export type SettingsTab =
  | "coding"
  | "life"
  | "system"
  | "models"
  | "providers"
  | "preferences"
  | "wardrobe"
  | "memory"
  | "security"
  | "extensions"
  | "social";

export const SETTINGS_TAB_KEYS: readonly SettingsTab[] = [
  "coding",
  "life",
  "system",
  "models",
  "providers",
  "preferences",
  "wardrobe",
  "memory",
  "security",
  "extensions",
  "social",
];

export const isSettingsTab = (value: unknown): value is SettingsTab =>
  typeof value === "string" && SETTINGS_TAB_KEYS.includes(value as SettingsTab);

export type RouteKey =
  | "reason_primary"
  | "reason_backup"
  | "vision_primary"
  | "asr_primary"
  | "tts_primary";

export type ClearScopes = ClearMemoryPayload;

export interface NewLoreDraft {
  key: string;
  value: string;
  secondary_keys: string;
  priority: number;
  is_active: boolean;
  insertion_position: string;
  scan_depth: number;
  scope: string;
  match_mode: string;
  case_sensitive: boolean;
}
