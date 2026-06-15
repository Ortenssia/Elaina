// Stardust Activity protocol types and operations.
//
// These types mirror the Rust domain contracts from
// crates/core/src/domain/activity/ and provide the frontend
// with a type-safe interface for Activity lifecycle, action
// submission, projection viewing, and GOD input.

import { dispatchProtocolCommand, dispatchProtocolPayload } from "./commandBus";

// ── Identity types ───────────────────────────────────────────────

export type ActivityInstanceId = string;
export type BranchId = string;
export type ParticipantId = string;
export type ActionWindowId = string;
export type ActionId = string;

// ── Lifecycle ────────────────────────────────────────────────────

export type ActivityLifecycleState =
  | "draft"
  | "lobby"
  | "running"
  | "paused"
  | "finished"
  | "faulted"
  | "abandoned";

// ── Participants ─────────────────────────────────────────────────

export interface ParticipantView {
  id: ParticipantId;
  display_name: string;
  controller_kind: "human" | "llm" | "none" | "scripted";
  controller_label?: string | null;
  team?: string | null;
}

export interface ObserverView {
  id: ParticipantId;
  display_name: string;
}

// ── Action schemas and windows ───────────────────────────────────

export interface ActionSchemaView {
  id: string;
  description: string;
  payload_schema: unknown;
}

export type WindowMode = "sequential" | "simultaneous_sealed" | "reaction";

export interface ActionWindowView {
  id: ActionWindowId;
  mode: WindowMode;
  participants: ParticipantId[];
  allowed_schemas: string[];
}

// ── Action intents ───────────────────────────────────────────────

export interface ActionIntentPayload {
  action_id?: ActionId;
  schema_id: string;
  actor: ParticipantId;
  payload: Record<string, unknown>;
  expected_state_hash?: string;
}

export interface ValidatedActionView {
  id: ActionId;
  schema_id: string;
  actor: ParticipantId;
  logical_time: number;
}

// ── Event projections ────────────────────────────────────────────

export interface CartridgeEventView {
  kind: string;
  payload: unknown;
}

export interface EventProjection {
  event_id: string;
  sequence: number;
  schema_id: string;
  actor: string;
  visible_cartridge_events: CartridgeEventView[];
  has_terminal_result: boolean;
  logical_time: number;
}

// ── Activity instance view (participant-visible) ─────────────────

export interface ActivityInstanceView {
  id: ActivityInstanceId;
  lifecycle_state: ActivityLifecycleState;
  cartridge_id: string;
  participants: ParticipantView[];
  observers: ObserverView[];
  active_window: ActionWindowView | null;
  legal_schemas: ActionSchemaView[];
  recent_events: EventProjection[];
  branch_id: BranchId;
  is_god_modified: boolean;
  state_content_hash: string;
  cartridge_projection: unknown;
  turn_status?: ActivityTurnStatus | null;
  controller_status?: ActivityControllerStatus;
}

export interface ActivityTurnStatus {
  round?: number | null;
  phase: string;
  headline: string;
  guidance: string;
  user_action_required: boolean;
  waiting_for: ParticipantId[];
  last_resolution?: string | null;
}

export interface ActivityControllerFault {
  participant_id: ParticipantId;
  stage?: "provider" | "parse" | "schema" | "rule" | "limit" | "unknown" | string;
  reason: string;
  recoverable: boolean;
}

export interface ActivityControllerStatus {
  state: "ready" | "pending" | "faulted";
  pending_participants: ParticipantId[];
  fault: ActivityControllerFault | null;
}

export interface ActivityControllerRunResult {
  status:
    | "waiting_human"
    | "finished"
    | "idle"
    | "paused"
    | "not_applicable"
    | ActivityLifecycleState;
  actions_submitted: number;
  fault?: ActivityControllerFault | null;
}

// ── GOD types ────────────────────────────────────────────────────

export interface GodPreview {
  summary: string;
  requires_confirmation: boolean;
  checkpoint_id?: string | null;
}

export type GodExecutionResult =
  | { kind: "executed"; branch_id: string; event_ids: string[] }
  | { kind: "rejected"; reasons: string[] }
  | { kind: "cancelled" };

// ── Effect types ─────────────────────────────────────────────────

export type EffectStatus =
  | "pending"
  | "running"
  | "completed"
  | "failed"
  | "cancelled"
  | "paused";

export interface EffectView {
  id: string;
  capability: string;
  status: EffectStatus;
  result?: unknown;
  error?: string | null;
}

// ── Logging ───────────────────────────────────────────────────────

function log(method: string, ...args: unknown[]) {
  if (import.meta.env.DEV) {
    console.debug(`[ActivityProtocol] ${method}`, ...args);
  }
}

// ── Protocol operations ───────────────────────────────────────────

export const activityProtocol = {
  // ── Lifecycle ──────────────────────────────────────────────────

  /** Create a new Activity instance. */
  createActivity: async (
    instance_id: ActivityInstanceId,
    cartridge_id: string,
  ): Promise<ActivityInstanceView> => {
    log("createActivity", { instance_id, cartridge_id });
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_write",
      { action: "activity_create", instance_id, cartridge_id },
    ) as Promise<ActivityInstanceView>;
  },

  /** Get the current view of an Activity instance. */
  getActivityView: async (
    instance_id: ActivityInstanceId,
    participant_id: ParticipantId = "user",
  ): Promise<ActivityInstanceView | null> => {
    log("getActivityView", instance_id);
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_read",
      { scope: "activity_view", instance_id, participant_id },
    ) as Promise<ActivityInstanceView | null>;
  },

  /** Transition lifecycle state. */
  transitionLifecycle: async (
    instance_id: ActivityInstanceId,
    target: ActivityLifecycleState,
  ): Promise<void> => {
    log("transitionLifecycle", { instance_id, target });
    await dispatchProtocolCommand(
      "runtime.elaina", "settings_write",
      { action: "activity_transition", instance_id, target },
    );
  },

  // ── Actions ────────────────────────────────────────────────────

  /** Submit an action intent. */
  submitAction: async (
    instance_id: ActivityInstanceId,
    intent: ActionIntentPayload,
  ): Promise<EventProjection | { rejected: string }> => {
    log("submitAction", { instance_id, intent });
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_write",
      { action: "activity_submit_action", instance_id, participant_id: intent.actor, intent },
    ) as Promise<EventProjection | { rejected: string }>;
  },

  /** Run runtime-owned LLM controllers until the next human or terminal state. */
  runControllers: async (
    instance_id: ActivityInstanceId,
    resume = false,
  ): Promise<ActivityControllerRunResult> => {
    log("runControllers", { instance_id, resume });
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_write",
      { action: "activity_run_controllers", instance_id, resume },
    ) as Promise<ActivityControllerRunResult>;
  },

  /** Import a supported legacy Werewolf snapshot into V6.1 authority. */
  importLegacyWerewolf: async (
    snapshot: unknown,
  ): Promise<ActivityInstanceView> => {
    log("importLegacyWerewolf");
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_write",
      { action: "activity_import_legacy_werewolf", snapshot },
    ) as Promise<ActivityInstanceView>;
  },

  /** Get legal action schemas for the current window. */
  getLegalSchemas: async (
    instance_id: ActivityInstanceId,
    participant_id: ParticipantId = "user",
  ): Promise<ActionSchemaView[]> => {
    log("getLegalSchemas", instance_id);
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_read",
      { scope: "activity_legal_schemas", instance_id, participant_id },
    ) as Promise<ActionSchemaView[]>;
  },

  // ── Projections ────────────────────────────────────────────────

  /** Get recent events projected for this participant. */
  getEventHistory: async (
    instance_id: ActivityInstanceId,
    limit?: number,
    participant_id: ParticipantId = "user",
  ): Promise<EventProjection[]> => {
    log("getEventHistory", { instance_id, limit });
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_read",
      { scope: "activity_event_history", instance_id, limit: limit ?? 20, participant_id },
    ) as Promise<EventProjection[]>;
  },

  // ── Checkpoints ────────────────────────────────────────────────

  /** Create a checkpoint. */
  createCheckpoint: async (
    instance_id: ActivityInstanceId,
  ): Promise<string> => {
    log("createCheckpoint", instance_id);
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_write",
      { action: "activity_create_checkpoint", instance_id },
    ) as Promise<string>;
  },

  // ── GOD ────────────────────────────────────────────────────────

  /** Parse input for GOD delimiters and preview the batch. */
  godPreview: async (
    instance_id: ActivityInstanceId,
    input: string,
  ): Promise<GodPreview | null> => {
    log("godPreview", { instance_id, input });
    // If no GOD delimiters, skip
    if (!input.includes("\u{27E6}")) return null;
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_write",
      { action: "activity_god_preview", instance_id, input },
    ) as Promise<GodPreview>;
  },

  /** Execute a previously previewed GOD batch. */
  godExecute: async (
    instance_id: ActivityInstanceId,
    confirmation = true,
  ): Promise<GodExecutionResult> => {
    log("godExecute", instance_id);
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_write",
      { action: "activity_god_execute", instance_id, confirmation },
    ) as Promise<GodExecutionResult>;
  },

  /** Generate the GOD delimiter shortcut. */
  godShortcut: (selectedText?: string): string => {
    if (selectedText) {
      return `\u{27E6}${selectedText}\u{27E7}`;
    }
    return "\u{27E6}\u{27E7}";
  },

  // ── Effects ────────────────────────────────────────────────────

  /** Get pending effects for an instance. */
  getPendingEffects: async (
    instance_id: ActivityInstanceId,
  ): Promise<EffectView[]> => {
    log("getPendingEffects", instance_id);
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_read",
      { scope: "activity_pending_effects", instance_id },
    ) as Promise<EffectView[]>;
  },

  /** Retry a failed effect. */
  retryEffect: async (effect_id: string): Promise<void> => {
    log("retryEffect", effect_id);
    await dispatchProtocolCommand(
      "runtime.elaina", "settings_write",
      { action: "activity_retry_effect", effect_id },
    );
  },

  /** Cancel a pending or running effect. */
  cancelEffect: async (effect_id: string): Promise<void> => {
    log("cancelEffect", effect_id);
    await dispatchProtocolCommand(
      "runtime.elaina", "settings_write",
      { action: "activity_cancel_effect", effect_id },
    );
  },

  // ── Branching ──────────────────────────────────────────────────

  /** List branches for an instance. */
  listBranches: async (
    instance_id: ActivityInstanceId,
  ): Promise<{ id: string; is_god_modified: boolean; event_count: number }[]> => {
    log("listBranches", instance_id);
    return dispatchProtocolPayload(
      "runtime.elaina", "settings_read",
      { scope: "activity_branches", instance_id },
    ) as Promise<{ id: string; is_god_modified: boolean; event_count: number }[]>;
  },
};

export default activityProtocol;
