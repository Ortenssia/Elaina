import type { ClearMemoryPayload } from "./commandBus";

export type SettingsTab =
  | "coding"
  | "life"
  | "system"
  | "models"
  | "providers"
  | "preferences"
  | "companion"
  | "status"
  | "traveler"
  | "wardrobe"
  | "memory"
  | "security"
  | "extensions"
  | "social";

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
