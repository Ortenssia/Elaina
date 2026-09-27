import type { ClearMemoryPayload } from "./commandBus";

export const SETTINGS_TAB_KEYS = [
  "coding",
  "life",
  "system",
  "models",
  "preferences",
  "wardrobe",
  "memory",
  "security",
  "extensions",
  "social",
] as const;

export type SettingsTab = (typeof SETTINGS_TAB_KEYS)[number];

export const isSettingsTab = (value: unknown): value is SettingsTab =>
  typeof value === "string" && SETTINGS_TAB_KEYS.includes(value as SettingsTab);

export const MODEL_ROUTE_KEYS = [
  "reason_primary",
  "reason_backup",
  "vision_primary",
  "asr_primary",
  "image_primary",
  "tts_primary",
  // Lumos roles: optional; an empty route follows reason_primary.
  "agent_primary",
  "memory_primary",
  "narrative_primary",
] as const;

/** Lumos role routes that follow the chat model while unassigned. */
export const LUMOS_ROLE_ROUTE_KEYS = ["agent_primary", "memory_primary", "narrative_primary"] as const;

export type RouteKey = (typeof MODEL_ROUTE_KEYS)[number];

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
