import type { TtsExportStatus } from "./tts";
export interface MemoryJobsSnapshot {
  counts: { pending: number; failed: number; skipped: number };
  jobs: Array<{
    id: number;
    attempts: number;
    status: "pending" | "failed" | "skipped";
    last_error: string;
    available_at: string;
    resolution_reason: string;
    resolved_by: string;
    resolved_at: string | null;
  }>;
}

import { invoke } from "@tauri-apps/api/core";
import type { ManagedWindowDescriptor, ManagedWindowId } from "./managedWindows";
import type { ProviderConfig, RuntimeConfig, TtsActivationResult, TtsServiceStatus, TtsProviderMatrixEntry, TtsModelCatalogEntry } from "./tts";
import type { GlobalShortcutSnapshot } from "./globalShortcutTypes";
import type { VoiceRuntimeMode, VoiceRuntimeModeStatus } from "./tts";

export interface RuntimeStatus {
  intimacy: number;
  mood: string;
  level_description: string;
}

export interface SkinInfo {
  name: string;
  path: string;
}

export interface ProviderDescriptor {
  id: string;
  kind: "llm" | "multimodal" | "tts" | "asr" | "vision" | "storage" | "renderer" | "device" | "custom" | string;
  name: string;
  vendor?: string | null;
  kinds?: Array<"llm" | "multimodal" | "tts" | "asr" | "vision" | "storage" | "renderer" | "device" | "custom" | string>;
  supported_capabilities: string[];
  config_schema: any;
  description: string;
}

export interface CapabilityDescriptor {
  id: string;
  kind: "dialogue" | "text_generation" | "speech_synthesis" | "speech_recognition" | "interactive_voice_lookup" | "vision_analysis" | "camera_capture" | "desktop_capture" | "knowledge_search" | "memory_mutation" | "window_control" | "rendering" | string;
  name: string;
  input_schema: any;
  output_schema: any;
  description: string;
  extra?: any;
}

export type ModelCatalogSource = "live" | "preset" | "manual";
export type ModelCatalogConfidence = "declared" | "inferred" | "unknown";
export type ModelCatalogStatus = "never" | "ok" | "stale" | "error";

export interface ModelCatalogModel {
  id: string;
  source: ModelCatalogSource;
  capabilities: string[];
  confidence: ModelCatalogConfidence;
  first_seen_at: string;
  last_seen_at: string;
}

export interface ModelCatalogProvider {
  host: string;
  endpoint?: string;
  source_id?: string;
  status: ModelCatalogStatus;
  fetched_at?: string | null;
  last_error?: string | null;
  models: ModelCatalogModel[];
}

export interface ModelCatalogSnapshot {
  version: number;
  providers: Record<string, ModelCatalogProvider>;
}

export interface AgentProfile {
  id: string;
  label: string;
  principal: string;
  model_route: string;
  allowed_capabilities: string[];
  default_enabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface SkinCatalog {
  success: boolean;
  skins: SkinInfo[];
  current_skin: string;
}

export interface MemoryCounts {
  dialogue_history: number;
  user_facts: number;
  episodic_milestones: number;
  world_book_total: number;
  world_book_custom: number;
  security_audit_log?: number;
  security_grants?: number;
}

export interface MemoryInfo {
  success: boolean;
  counts: MemoryCounts;
}

export interface ProcessGroupMemorySnapshot {
  self_working_set_bytes: number | null;
  self_private_bytes: number | null;
  descendant_count: number;
  webview2_descendant_count: number;
  python_descendant_count: number;
  python_descendant_working_set_bytes: number | null;
  descendant_working_set_bytes: number | null;
  total_working_set_bytes: number | null;
  method: string;
}

export interface MemoryReleaseReport {
  status: "supported" | "degraded" | "unsupported" | string;
  before: { working_set_bytes: number | null; private_bytes: number | null };
  after: { working_set_bytes: number | null; private_bytes: number | null };
  group_before: ProcessGroupMemorySnapshot;
  group_after: ProcessGroupMemorySnapshot;
  working_set_reduced_bytes: number | null;
  embedding_entries_cleared: number;
  lore_cache_cleared: boolean;
  tts_services_stopped: number;
  active_speech_skipped: boolean;
  actions: string[];
  limitations: string[];
}

export interface ClearMemoryPayload {
  dialogue_history: boolean;
  user_facts: boolean;
  episodic_milestones: boolean;
  custom_lore: boolean;
  reset_character_state: boolean;
}

export interface LoreEntry {
  key: string;
  value: string;
  is_active: boolean;
  source: string;
  secondary_keys: string;
  priority: number;
  insertion_position: string;
  scan_depth: number;
  scope: string;
  match_mode: string;
  case_sensitive: boolean;
}

export type LoreUpsertPayload = LoreEntry;

export interface DialogueTurnToolPolicy {
  allowed_capabilities: string[];
  max_tool_calls: number;
  require_first_tool?: string;
}

export interface DialogueTurnContext {
  origin: "direct" | "timed_roast" | "idle_greeting" | "life_intent" | "vision";
  proactive_kind?: string;
  tool_policy?: DialogueTurnToolPolicy;
}

export interface DialogueTextOptions {
  audioContext?: string;
  sessionId: string;
  turnContext?: DialogueTurnContext;
  visionContext?: string;
}

export type DialogueTextDraftOptions = Omit<DialogueTextOptions, "sessionId"> & {
  sessionId?: string;
};

export interface DialogueCommandHandle {
  correlationId: string;
  completion: Promise<void>;
}

export interface SpeechCommandHandle {
  correlationId: string;
  completion: Promise<void>;
}

export type DialogueInterruptionKind =
  | "direct_send"
  | "polite_stop"
  | "synthesis_replaced"
  | "turn_timeout";

export interface DialogueInterruptionRequest {
  kind: DialogueInterruptionKind;
  turn_id?: string;
  speech_id?: string;
  elapsed_seconds?: number;
  duration_seconds?: number;
  played_ratio?: number;
  requested_at?: string;
}

export interface DialogueInterruptionResult {
  interruption_kind: DialogueInterruptionKind;
  relationship_impact: {
    intimacy_loss: number;
    trust_loss: number;
    cue_required: boolean;
  };
  visible_intimacy?: number | null;
}

export interface InteractiveVoiceResponse {
  wav_path: string;
  voice_key: string;
  voice_group: string;
  category: string;
  fallback_used: boolean;
}

export interface CharacterSummary {
  id: string;
  name: string;
  display_name: string;
  outfit_count: number;
  languages: string[];
  health?: {
    status: "ready" | "degraded" | "broken" | string;
    issue_count: number;
    issues: Array<{ code: string; message: string }>;
    persona_files: string[];
  };
}

export interface CharacterCatalog {
  success: boolean;
  characters: CharacterSummary[];
  active_character_id: string;
}

export type TaskStatus = "pending" | "running" | "completed" | "failed" | "cancelled";

export interface TaskRecord {
  id: string;
  title: string;
  source: string;
  priority: number;
  schedule?: string | null;
  status: TaskStatus;
  required_capabilities: string[];
  memory_context: unknown;
  last_error?: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateTaskPayload {
  title: string;
  id?: string;
  priority?: number;
  schedule?: string | null;
  required_capabilities?: string[];
  memory_context?: unknown;
}

export type ActionPlanStatus = "planned" | "running" | "completed" | "failed" | "cancelled";
export type ActionStepStatus = "pending" | "running" | "completed" | "failed" | "skipped";

export interface ActionStep {
  id: string;
  modality: string;
  target: string;
  command_kind: string;
  payload: unknown;
  status: ActionStepStatus;
  result?: unknown | null;
  error?: string | null;
}

export interface ActionPlan {
  id: string;
  task_id: string;
  status: ActionPlanStatus;
  cursor: number;
  steps: ActionStep[];
  created_at: string;
  updated_at: string;
}

export type ScheduleTrigger = "startup" | "interval" | "idle" | "manual";
export type SchedulerJobStatus = "enabled" | "disabled";

export interface SchedulerJob {
  id: string;
  title: string;
  trigger: ScheduleTrigger;
  status: SchedulerJobStatus;
  priority: number;
  interval_minutes?: number | null;
  idle_after_minutes?: number | null;
  auto_execute: boolean;
  required_capabilities: string[];
  memory_context: unknown;
  steps: ActionStep[];
  last_task_id?: string | null;
  last_plan_id?: string | null;
  last_run_at?: string | null;
  created_at: string;
  updated_at: string;
}

export interface SchedulerRunResult {
  job: SchedulerJob;
  task: TaskRecord;
  plan: ActionPlan;
  executed: boolean;
}

export interface SchedulerTickResult {
  success: boolean;
  tick: "startup" | "interval" | "idle" | "all" | string;
  idle_minutes?: number | null;
  triggered: SchedulerRunResult[];
  failed: Array<{ job_id: string; error: string }>;
}

export interface SchedulerState {
  version: string;
  state_path: string;
  jobs: SchedulerJob[];
}

export type ProactiveModeId = "focus" | "quiet" | "companion" | "maintenance";

export interface ProactiveMode {
  id: ProactiveModeId;
  label: string;
  scheduler_behavior: string;
  auto_execute: string;
  interruption_policy: string;
}

export interface AutoExecutePolicy {
  mode: ProactiveModeId;
  auto_execute_allowed: boolean;
  allowed_job_ids: string[];
  queue_only_job_ids: string[];
  blocked_job_ids: string[];
  review_required_capabilities: string[];
}

export interface TimelineItem {
  id: string;
  kind: "task" | "action_plan" | string;
  title: string;
  status: string;
  priority: number;
  source: string;
  updated_at: string;
  interruptible: boolean;
  linked_id?: string | null;
}

export interface PermissionCenterSummary {
  active_grants: number;
  expired_grants: number;
  denied_audit_entries: number;
  recent_audit_entries: number;
  protected_surfaces: string[];
}

export interface ProactiveOsSnapshot {
  version: string;
  current_mode: ProactiveModeId;
  modes: ProactiveMode[];
  auto_execute_policy: AutoExecutePolicy;
  timeline: TimelineItem[];
  permission_center: PermissionCenterSummary;
}

export interface MemoryLayerProfile {
  id: string;
  label: string;
  count: number;
  writable: boolean;
  description: string;
}

export interface MemoryAuditItem {
  kind: string;
  summary: string;
  source: string;
}

export interface MemoryProfile {
  layers: MemoryLayerProfile[];
  audit: MemoryAuditItem[];
}

export interface ReadinessCheck {
  id: string;
  ok: boolean;
  details: unknown;
}

export interface ToolStatus {
  available: boolean;
  path: string | null;
}

export interface CapabilitySupportStatus {
  status: "supported" | "degraded" | "unsupported" | "unknown" | string;
  detail: string;
}

export interface PlatformSupportSnapshot {
  os: string;
  arch: string;
  tauri_shell_supported: boolean;
  webview_family: string;
  asset_scope_root: string;
  tools: Record<string, ToolStatus>;
  capabilities: Record<string, CapabilitySupportStatus>;
  tray_online: boolean;
}

export interface ReadinessGate {
  version: string;
  ready: boolean;
  checks: ReadinessCheck[];
}

export interface RelationshipBehaviorProfile {
  warmth: number;
  proactive_weight_multiplier: number;
  self_disclosure: string;
  teasing_allowed: boolean;
  physical_distance: string;
  expression_bias: string;
  dialogue_modifier: string;
}

export interface RelationshipThreshold {
  phase: string;
  min_score: number;
  description: string;
}

export interface RelationshipMemory {
  key: string;
  summary: string;
  created_at: string;
}

export interface RelationshipMilestone {
  id: string;
  kind: string;
  title: string;
  description: string;
  occurred_at: string;
  phase_at_time: string;
}

export interface OfflineTravelStory {
  premise: string;
  beats: string[];
  lingering_thought: string;
  based_on_chat_at?: string | null;
}

export interface OfflineTravelBridgeSnapshot {
  last_observed_at: string;
  resumed_at: string;
  scene: string;
  story?: OfflineTravelStory | null;
}

export interface LifeStateSnapshot {
  version: string;
  persistence: {
    kind:
      | "current"
      | "migrated"
      | "recovered"
      | "missing"
      | "corrupt"
      | "unsupported_future"
      | "save_failed";
    writable: boolean;
    detail: string;
    backup_path?: string | null;
    preserved_corrupt_path?: string | null;
  };
  tick_count: number;
  last_tick_at: string;
  last_interaction_at?: string | null;
  offline_travel_bridge?: OfflineTravelBridgeSnapshot | null;
  needs: {
    curiosity: number;
    expression: number;
    connection: number;
    rest: number;
    dominant: string;
    dominant_raw?: string;
    hint: string;
  };
  emotion: {
    valence: number;
    arousal: number;
    mood: string;
    last_event?: {
      kind: string;
      happened_at: string;
      effect: string;
    } | null;
  };
  energy: {
    level: number;
    label: string;
    can_be_proactive: boolean;
  };
  time: {
    phase: string;
    phase_description: string;
    day_of_week: number;
    is_weekend: boolean;
    season: string;
    local_hour?: number;
    utc_offset_minutes?: number;
    minutes_since_last_interaction?: number | null;
    days_since_last_interaction?: number | null;
    absence?: string;
    absence_guidance?: string;
    description: string;
    dialogue_context?: string;
    season_hint?: string;
    rhythm?: {
      id: string;
      label: string;
      dialogue_tone: string;
      greeting_style: string;
      proactive_weight: number;
      emotion_baseline: {
        valence: number;
        arousal: number;
      };
      need_weights: {
        curiosity: number;
        expression: number;
        connection: number;
        rest: number;
      };
      energy_multipliers: {
        recharge: number;
        drain: number;
      };
    };
  };
  relationship?: {
    version: string;
    phase: string;
    intimacy: number;
    trust: number;
    shared_experience_count: number;
    interaction_density_today: number;
    interaction_streak_days: number;
    longest_interaction_streak_days: number;
    last_interaction_date?: string | null;
    behavior: RelationshipBehaviorProfile;
    thresholds: RelationshipThreshold[];
    key_shared_memories: RelationshipMemory[];
    milestones: RelationshipMilestone[];
  };
  expression: {
    mood: string;
    expression_id: string;
    motion_group: string;
    voice_tone: string;
    dialogue_style: string;
    need_hint: string;
    trace: {
      emotion_event?: unknown;
      dominant_need: string;
      energy: string;
      time_phase: string;
      relationship_phase?: string;
    };
  };
}

export interface GrowthMarker {
  id: string;
  text: string;
  created_at: string;
}

export interface DiaryArtifact {
  path: string;
  kind: string;
  title: string;
  modified: string;
}

export interface LifeNarrativeSnapshot {
  growth_markers: GrowthMarker[];
  reflection_summary: string | null;
  diaries: DiaryArtifact[];
}

export type UserPresence = "active" | "passive" | "away" | "returning";

export interface ActivityPatterns {
  hourly_active_ticks: number[];
  total_observed_ticks: number;
  observed_days: string[];
  current_session_ticks: number;
  completed_session_ticks: number[];
}

export interface EnvironmentStateSnapshot {
  presence: UserPresence;
  last_active_at: string;
  screen_context: string | null;
  permission_granted: boolean;
  activity_patterns: ActivityPatterns;
  policy: {
    support: "supported" | "disabled" | "unsupported";
    presence: UserPresence;
    classification: string | null;
    suppress_low_priority_interruptions: boolean;
    allow_return_check_in: boolean;
    reason: string;
    learned_active_window?: {
      start_hour: number;
      end_hour: number;
      confidence: number;
      observed_days: number;
      estimated_session_minutes: number;
    } | null;
  };
}

export type MonologueKind =
  | "reflection"
  | "observation"
  | "desire"
  | "worry"
  | "curiosity"
  | "memory_trigger";

export interface InternalMonologueEntry {
  id: string;
  kind: MonologueKind;
  thought: string;
  created_at: string;
  trigger: string;
  state: {
    mood: string;
    valence: number;
    arousal: number;
    dominant_need: string;
    curiosity: number;
    expression: number;
    connection: number;
    rest: number;
    energy_label: string;
    energy_level: number;
    time_phase: string;
    minutes_since_last_interaction?: number | null;
    tick_count: number;
  };
}

export interface InternalMonologueSnapshot {
  version: string;
  private: boolean;
  promoted_to_dialogue: boolean;
  max_entries: number;
  total_entries: number;
  entries: InternalMonologueEntry[];
}

export type LifeIntentKind =
  | "greet"
  | "ask_question"
  | "share_thought"
  | "suggest_activity"
  | "check_on_user"
  | "explore_interest"
  | "rest";

export type LifeIntentStatus =
  | "pending"
  | "queued"
  | "executed"
  | "expired"
  | "suppressed"
  | "failed";

export interface LifeIntent {
  id: string;
  kind: LifeIntentKind;
  priority: number;
  source_state: {
    mood: string;
    dominant_need: string;
    energy_label: string;
    energy_level: number;
    time_phase: string;
    rhythm_id: string;
    relationship_phase: string;
    reason: string;
  };
  suggested_action: {
    title: string;
    dialogue_seed: string;
    auto_execute_hint: boolean;
    requires_user_attention: boolean;
  };
  created_at: string;
  expires_at: string;
  ttl_seconds: number;
  status: LifeIntentStatus;
  scheduler_task_id?: string | null;
  action_plan_id?: string | null;
  queue_policy?: string | null;
}

export interface LifeIntentHistoryEntry {
  intent: LifeIntent;
  resolved_at: string;
  reason: string;
}

export interface LifeIntentSnapshot {
  version: string;
  active: LifeIntent[];
  history: LifeIntentHistoryEntry[];
  max_history: number;
  total_history: number;
}

export interface CustomAgentMessage { role: "user" | "assistant"; content: string; }

export interface CustomAgentRequest {
  provider: string;
  model: string;
  system_prompt: string;
  messages: CustomAgentMessage[];
  output_schema?: Record<string, unknown>;
  conversation_id?: string;
  participant_id?: string;
}

export interface VisionAnalyzePayload {
  instruction: string;
  image_paths: string[];
  /** Bounded follow-up kind ("manual_vision" | "proactive_roast").
   * Omitted/unknown resolves to manual vision. */
  follow_up_kind?: string;
  /** Cache-scoped capture path carried through for safe cleanup. Only
   * the dedicated proactive-capture entry point produces this. */
  capture_path?: string;
}

export interface DesktopCapturePayload { include_mascot: boolean; }

export interface CameraFramePayload { data_url: string; }

export interface SecurityAuditEntry {
  id: number;
  timestamp: string;
  command_id: string;
  correlation_id: string;
  causation_id: string;
  source: string;
  target: string;
  kind: string;
  protected: number;
  allowed: number;
  reason: string;
  allowed_sources: string;
}

export interface SecurityGrant {
  id: number;
  source: string;
  target: string;
  kind: string;
  allowed: boolean;
  reason: string;
  scope_json: unknown;
  expires_at?: string | null;
  granted_by: string;
  created_at: string;
  updated_at: string;
}

// ── Proactive visual-roast grant + governed capture result types ────
// The grant is the single source of truth for the visual-roast checkbox;
// there is no duplicate boolean in companion config that could drift.

export interface ProactiveVisualRoastGrantState {
  /** Fixed principal this grant scopes to. */
  source: string;
  /** Fixed capability this grant targets. */
  target: string;
  /** Fixed payload origin tag the capture must carry. */
  origin: string;
  /** True only when a non-expired matching grant exists. */
  granted: boolean;
}

export interface ProactiveVisualRoastGrantResult {
  success: boolean;
  source: string;
  target: string;
  origin: string;
  /** Resolved active state after the upsert/revoke. */
  granted: boolean;
}

/** Result of a governed proactive desktop capture dispatch. */
export interface ProactiveCaptureResult {
  ok: boolean;
  status: string;
  /** Nested command payload; carries the capture `path` on success. */
  payload: { path?: string; [key: string]: unknown };
  origin: string;
}

export interface ServiceLogTail {
  id: string;
  log_path?: string | null;
  tail: string;
}

export interface DiagnosticsBundle {
  version: string;
  generated_at: string;
  readiness_gate: unknown;
  degraded_state: {
    status: "ready" | "degraded" | string;
    failed_tasks: number;
    running_tasks: number;
    failed_action_plans: number;
    running_action_plans: number;
    scheduler_jobs: number;
    supervisor_policy: {
      restart_limit: number;
      degraded_state_visible: boolean;
      recovery_command: string;
      log_tail_command: string;
    };
  };
  scheduler_recovery: {
    state_path: string;
    state_readable: boolean;
    corruption_recovery: string;
    recovered_job_count: number;
  };
  backup_restore: {
    checkpoint_dir: string;
    database_authority: string;
    backup_format: string;
    smoke_manifest: string[];
    restore_order: string[];
  };
  task_count: number;
  action_plan_count: number;
  recent_security_audit: unknown[];
}

export interface DiagnosticsWriteResult {
  success: boolean;
  path: string;
  bundle: DiagnosticsBundle;
}

export interface ElainaBrowserOpenPayload {
  url: string;
  title?: string;
}

export interface BrowserCacheClearResult {
  success: boolean;
  cache_path: string;
  removed_files: number;
}

export interface HitZoneDescriptor {
  id: string;
  name: string;
  rect?: { x: number; y: number; width: number; height: number } | null;
  reaction_type: string;
  dialogue_keys: string[];
}

export interface Bounds { x: number; y: number; width: number; height: number; }

export type HitBehavior = "pass_through" | "interactive" | "drag" | "block";

export interface HitRegion {
  id: string;
  bounds: Bounds;
  behavior: HitBehavior;
  alpha_threshold?: number;
  metadata?: Record<string, unknown>;
}

export type CommandKind =
  | "dialogue_send_text"
  | "dialogue_send_audio"
  | "dialogue_interrupt"
  | "camera_capture"
  | "desktop_capture"
  | "dialogue_custom_agent"
  | "knowledge_search"
  | "render_resource_read"
  | "settings_read"
  | "settings_write"
  | "speech_interactive_voice"
  | "speech_service_start"
  | "speech_service_start_all"
  | "speech_service_stop"
  | "speech_service_restart"
  | "speech_service_logs"
  | "speech_service_recover"
  | "speech_service_activate"
  | "speech_service_status"
  | "speech_runtime_mode_read"
  | "speech_runtime_mode_set"
  | "speech_provider_matrix"
  | "speech_transcribe"
  | "speech_synthesize"
  | "speech_cancel"
  | "state_update"
  | "vision_analyze"
  | "window_launch_mode_read"
  | "window_open"
  | "window_close"
  | "window_quit"
  | "pointer_position_read"
  | "plugin_invoke"
  | "window_click_through_update";

interface AppCommandEnvelope {
  protocol_version: "elaina.backend.v1.0";
  id: string;
  source: string;
  target: string;
  kind: CommandKind;
  correlation_id?: string;
  causation_id?: string;
  payload: Record<string, unknown>;
  timestamp: string;
}

interface ProtocolErrorEnvelope {
  kind: string | Record<string, unknown>;
  code: string;
  message: string;
  retryable?: boolean;
  details?: unknown;
}

interface CommandResultEnvelope<TPayload = unknown> {
  protocol_version: string;
  command_id: string;
  ok: boolean;
  status: string;
  correlation_id?: string | null;
  payload?: TPayload;
  error?: ProtocolErrorEnvelope | null;
  timestamp: string;
}

interface PathPayload {
  path?: string;
}

const randomUuid = () => {
  const cryptoApi = globalThis.crypto;
  if (typeof cryptoApi?.randomUUID === "function") return cryptoApi.randomUUID();
  if (!cryptoApi || typeof cryptoApi.getRandomValues !== "function") {
    throw new Error("Secure client protocol ID generation is unavailable");
  }

  const bytes = cryptoApi.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, (value) => value.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
};

export const newClientProtocolId = (prefix: string) => `${prefix}_${randomUuid()}`;

export const dispatchProtocolCommand = async <TPayload = unknown>(
  target: string,
  kind: CommandKind,
  payload: Record<string, unknown>,
  correlationPrefix: "turn" | "task" = "task",
) => {
  const command: AppCommandEnvelope = {
    protocol_version: "elaina.backend.v1.0",
    id: newClientProtocolId("cmd"),
    source: "ui.frontend",
    target,
    kind,
    correlation_id: newClientProtocolId(correlationPrefix),
    payload,
    timestamp: new Date().toISOString(),
  };
  return invokeProtocolCommand<TPayload>(command);
};

const invokeProtocolCommand = async <TPayload = unknown>(command: AppCommandEnvelope) => {
  const result = await invoke<CommandResultEnvelope<TPayload>>("dispatch_app_command", { command });
  if (!result.ok) {
    throw new Error(result.error?.message ?? `Command ${result.command_id} failed`);
  }
  return result;
};

export const dispatchProtocolPayload = async <TPayload>(
  target: string,
  kind: CommandKind,
  payload: Record<string, unknown>,
  correlationPrefix: "turn" | "task" = "task",
) => {
  const result = await dispatchProtocolCommand<TPayload>(target, kind, payload, correlationPrefix);
  return result.payload as TPayload;
};

const dialogueTextPayload = (text: string, options: DialogueTextOptions) => {
  const payload: Record<string, unknown> = { text };
  const audioContext = options.audioContext?.trim();
  const sessionId = options.sessionId?.trim();
  const visionContext = options.visionContext?.trim();
  if (
    !sessionId
    || sessionId !== options.sessionId
    || !/^[A-Za-z0-9._:-]{1,128}$/.test(sessionId)
  ) {
    throw new Error("Dialogue dispatch requires a canonical explicit sessionId");
  }
  if (audioContext) payload.audio_context = audioContext;
  payload.session_id = sessionId;
  if (options.turnContext) payload.turn_context = options.turnContext;
  if (visionContext) payload.vision_context = visionContext;
  return payload;
};

const startDialogueTextDispatch = (
  text: string,
  options: DialogueTextOptions,
  onPrepared?: (correlationId: string) => void,
): DialogueCommandHandle => {
  const correlationId = newClientProtocolId("turn");
  const command: AppCommandEnvelope = {
    protocol_version: "elaina.backend.v1.0",
    id: newClientProtocolId("cmd"),
    source: "ui.frontend",
    target: "engine.dialogue",
    kind: "dialogue_send_text",
    correlation_id: correlationId,
    payload: dialogueTextPayload(text, options),
    timestamp: new Date().toISOString(),
  };
  onPrepared?.(correlationId);
  return {
    correlationId,
    completion: invokeProtocolCommand(command).then(() => undefined),
  };
};

type SpeechSynthesisRoute =
  | { sessionId: string; scope: "standalone" }
  | { sessionId: string; scope: "dialogue"; turnId: string };

const startSpeechSynthesisDispatch = (
  text: string,
  mood: string,
  route: SpeechSynthesisRoute,
  voiceLanguage?: string,
  onPrepared?: (correlationId: string) => void,
): SpeechCommandHandle => {
  const correlationId = newClientProtocolId("task");
  const command: AppCommandEnvelope = {
    protocol_version: "elaina.backend.v1.0",
    id: newClientProtocolId("cmd"),
    source: "ui.frontend",
    target: "engine.multimodal",
    kind: "speech_synthesize",
    correlation_id: correlationId,
    payload: {
      text,
      mood,
      session_id: route.sessionId,
      surface_mode: "companion",
      standalone: route.scope === "standalone",
      ...(route.scope === "dialogue" ? { turn_id: route.turnId } : {}),
      ...(voiceLanguage ? { voice_language: voiceLanguage } : {}),
    },
    timestamp: new Date().toISOString(),
  };
  onPrepared?.(correlationId);
  return {
    correlationId,
    completion: invokeProtocolCommand(command).then(() => undefined),
  };
};

const dispatchDialogueText = (text: string, options: DialogueTextOptions) =>
  startDialogueTextDispatch(text, options).completion;

export const commandBus = {
  quitApp: () =>
    dispatchProtocolCommand("window.main", "window_quit", {}).then(() => undefined),

  getLaunchMode: () =>
    dispatchProtocolPayload<string>("window.main", "window_launch_mode_read", {}),

  getRegisteredProviders: () =>
    invoke<ProviderDescriptor[]>("get_registered_providers").then((provs) =>
      provs.map((p) => ({
        ...p,
        kind: typeof p.kind === "string" ? p.kind : (p.kind && (p.kind as any).custom) || Object.keys(p.kind as any)[0] || "",
      }))
    ),

  getRegisteredCapabilities: () =>
    invoke<CapabilityDescriptor[]>("get_registered_capabilities").then((caps) =>
      caps.map((c) => ({
        ...c,
        kind: typeof c.kind === "string" ? c.kind : (c.kind && (c.kind as any).custom) || Object.keys(c.kind as any)[0] || "",
      }))
    ),

  // ── Agent Profiles (protocol surface — Fix 6) ─────────────────

  getAgentProfilesViaProtocol: () =>
    dispatchProtocolPayload<{ profiles: AgentProfile[]; active_id: string | null }>(
      "runtime.elaina",
      "settings_read",
      { scope: "agent_profiles" },
    ),

  upsertAgentProfileViaProtocol: (profile: AgentProfile) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "upsert_agent_profile",
      profile,
    }).then(() => undefined),

  deleteAgentProfileViaProtocol: (id: string) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "delete_agent_profile",
      id,
    }).then(() => undefined),

  setActiveAgentProfileViaProtocol: (id: string) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "set_active_agent_profile",
      id,
    }).then(() => undefined),

  getStatus: () =>
    dispatchProtocolPayload<RuntimeStatus>(
      "runtime.elaina",
      "settings_read",
      { scope: "status" },
    ),

  getRuntimeConfig: () =>
    dispatchProtocolPayload<RuntimeConfig>(
      "runtime.elaina",
      "settings_read",
      { scope: "runtime_config" },
    ),

  saveRuntimeConfig: (config: RuntimeConfig) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "save_runtime_config",
      config,
    }).then(() => undefined),

  getGlobalShortcuts: () =>
    dispatchProtocolPayload<GlobalShortcutSnapshot>("runtime.elaina", "settings_read", { scope: "global_shortcuts" }),

  upsertProviderConfig: (providerId: string, provider: ProviderConfig, expectedProvider: ProviderConfig | null) =>
    dispatchProtocolPayload<{ success: boolean; providers: Record<string, ProviderConfig> }>(
      "runtime.elaina", "settings_write", {
        action: "upsert_provider_config",
        provider_id: providerId,
        provider,
        expected_provider: expectedProvider,
      },
    ),

  // ── Model catalog (shared by Providers and Models surfaces) ────

  getModelCatalog: () =>
    dispatchProtocolPayload<ModelCatalogSnapshot>(
      "runtime.elaina",
      "settings_read",
      { scope: "model_catalog" },
    ),

  refreshProviderModels: (provider: string, provider_config?: ProviderConfig) =>
    dispatchProtocolPayload<ModelCatalogProvider>(
      "runtime.elaina",
      "settings_write",
      { action: "refresh_provider_models", provider, provider_config },
    ),

  upsertManualModel: (provider: string, model: string, provider_config?: ProviderConfig) =>
    dispatchProtocolPayload<ModelCatalogProvider>(
      "runtime.elaina",
      "settings_write",
      { action: "upsert_manual_model", provider, model, provider_config },
    ),

  seedProviderPresets: (provider: string, models: string[]) =>
    dispatchProtocolPayload<ModelCatalogProvider>(
      "runtime.elaina",
      "settings_write",
      { action: "seed_provider_presets", provider, models },
    ),

  removeProviderModels: (provider: string) =>
    dispatchProtocolCommand(
      "runtime.elaina",
      "settings_write",
      { action: "remove_provider_models", provider },
    ).then(() => undefined),

  renameProviderModels: (from: string, to: string) =>
    dispatchProtocolCommand(
      "runtime.elaina",
      "settings_write",
      { action: "rename_provider_models", from, to },
    ).then(() => undefined),

  getSystemStats: () =>
    invoke<string>("get_system_stats"),

  releaseMemory: () =>
    invoke<MemoryReleaseReport>("release_memory"),

  getSkins: () =>
    dispatchProtocolPayload<SkinCatalog>(
      "runtime.elaina",
      "settings_read",
      { scope: "skins" },
    ),

  setSkin: (skinPath: string) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "set_skin",
      skin_path: skinPath,
    }),

  wardrobeRefreshCache: (skinPath: string) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "wardrobe_refresh_cache",
      skin_path: skinPath,
    }),

  wardrobeCommitPreview: (previewToken: string, baselineRevision: number) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "wardrobe_commit_preview",
      preview_token: previewToken,
      baseline_revision: baselineRevision,
    }),

  wardrobeCancelPreview: (previewToken: string, baselineRevision: number) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "wardrobe_cancel_preview",
      preview_token: previewToken,
      baseline_revision: baselineRevision,
    }),

  // Outfit persona and voice profile
  getOutfitProfile: (skinPath: string) =>
    dispatchProtocolPayload<{
      skin_prompt: string;
      description: string;
      voice?: {
        default_mood: string;
        speed: number;
        style_weight: number;
        rhythm_variation: number;
        voice_variation: number;
        pause_variation: number;
      } | null;
    }>("runtime.elaina", "settings_read", {
      scope: "outfit_profile",
      skin_path: skinPath,
    }),

  saveOutfitProfile: (skinPath: string, profile: {
    skin_prompt: string;
    description: string;
    voice?: {
      default_mood: string;
      speed: number;
      style_weight: number;
      rhythm_variation: number;
      voice_variation: number;
      pause_variation: number;
    } | null;
  }) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "save_outfit_profile",
      skin_path: skinPath,
      profile,
    }),

  forceMood: (mood: string) =>
    dispatchProtocolCommand("runtime.elaina", "state_update", {
      action: "force_state",
      mood,
    }).then(() => undefined),

  recordCompanionInteraction: (interaction: "head" | "body") =>
    dispatchProtocolPayload<number>("runtime.elaina", "state_update", {
      action: "record_companion_interaction",
      interaction,
    }),

  getMemoryJobs: () =>
    dispatchProtocolPayload<MemoryJobsSnapshot>("runtime.elaina", "settings_read", { scope: "memory_jobs" }),

  resolveMemoryJob: (jobId: number, action: "retry" | "skip", reason: string) =>
    dispatchProtocolPayload<{ success: boolean }>("runtime.elaina", "settings_write", {
      action: action === "retry" ? "retry_memory_job" : "skip_memory_job",
      job_id: jobId,
      reason,
    }),

  getMemoryInfo: () =>
    dispatchProtocolPayload<MemoryInfo>(
      "runtime.elaina",
      "settings_read",
      { scope: "memory_info" },
    ),

  getMemoryProfile: () =>
    dispatchProtocolPayload<MemoryProfile>(
      "runtime.elaina",
      "settings_read",
      { scope: "memory_profile" },
    ),

  getReadinessGate: () =>
    dispatchProtocolPayload<ReadinessGate>(
      "runtime.elaina",
      "settings_read",
      { scope: "readiness_gate" },
    ),

  getPlatformCompatibility: () =>
    dispatchProtocolPayload<PlatformSupportSnapshot>(
      "runtime.elaina",
      "settings_read",
      { scope: "platform_compatibility" },
    ),

  clearMemory: (payload: ClearMemoryPayload) =>
    dispatchProtocolCommand("runtime.elaina", "state_update", {
      action: "clear_memory",
      ...payload,
    }).then(() => undefined),

  getLoreEntries: () =>
    dispatchProtocolPayload<LoreEntry[]>("runtime.elaina", "knowledge_search", {
      action: "lore_entries",
    }),

  upsertLoreEntry: (payload: LoreUpsertPayload) =>
    dispatchProtocolCommand("runtime.elaina", "knowledge_search", {
      action: "upsert_lore_entry",
      ...payload,
    }).then(() => undefined),

  deleteLoreEntry: (key: string) =>
    dispatchProtocolCommand("runtime.elaina", "knowledge_search", {
      action: "delete_lore_entry",
      key,
    }).then(() => undefined),

  getTtsServiceStatus: () =>
    dispatchProtocolPayload<TtsServiceStatus[]>("service.tts", "speech_service_status", {}),

  getVoiceRuntimeMode: (service = "style-bert-vits2-jpextra") =>
    dispatchProtocolPayload<VoiceRuntimeModeStatus>("service.tts", "speech_runtime_mode_read", { service }),

  setVoiceRuntimeMode: (mode: VoiceRuntimeMode, service = "style-bert-vits2-jpextra") =>
    dispatchProtocolPayload<VoiceRuntimeModeStatus>("service.tts", "speech_runtime_mode_set", { mode, service }),

  getTtsProviderMatrix: () =>
    dispatchProtocolPayload<TtsProviderMatrixEntry[]>("service.tts", "speech_provider_matrix", {}),

  startTtsService: (service: string) =>
    dispatchProtocolCommand("service.tts", "speech_service_start", { service }).then(
      () => undefined,
    ),

  prepareTtsService: (service: string, model: string) =>
    dispatchProtocolCommand("service.tts", "speech_service_start", { service, model, verify_ready: true }).then(() => undefined),

  startAllTtsServices: () =>
    dispatchProtocolCommand("service.tts", "speech_service_start_all", {}).then(() => undefined),

  activateTtsProvider: (provider: string, model: string, voice_language: string) =>
    dispatchProtocolPayload<TtsActivationResult>(
      "service.tts",
      "speech_service_activate",
      { provider, model, voice_language },
    ),

  stopTtsService: (service: string) =>
    dispatchProtocolCommand("service.tts", "speech_service_stop", { service }).then(
      () => undefined,
    ),

  restartTtsService: (service: string) =>
    dispatchProtocolCommand("service.tts", "speech_service_restart", { service }).then(
      () => undefined,
    ),

  getTtsServiceLogs: (service: string, maxBytes: number = 16_384) =>
    dispatchProtocolPayload<ServiceLogTail>("service.tts", "speech_service_logs", {
      service,
      max_bytes: maxBytes,
    }),

  recoverFailedTtsServices: () =>
    dispatchProtocolPayload<TtsServiceStatus[]>("service.tts", "speech_service_recover", {}),

  getAvatarPath: () =>
    dispatchProtocolPayload<string>("capability.renderer_resource", "render_resource_read", {
      resource: "avatar_path",
    }),

  getFontPath: () =>
    dispatchProtocolPayload<string>("capability.renderer_resource", "render_resource_read", {
      resource: "font_path",
    }),

  loadMascotLayout: <TLayout>() =>
    dispatchProtocolPayload<TLayout>("capability.renderer_resource", "render_resource_read", {
      resource: "mascot_layout",
    }),

  sendDialogueText: (text: string, options: DialogueTextOptions) =>
    dispatchDialogueText(text, options),

  startDialogueTextTracked: (
    text: string,
    options: DialogueTextOptions,
    onPrepared?: (correlationId: string) => void,
  ) => startDialogueTextDispatch(text, options, onPrepared),

  interruptDialogue: (request: DialogueInterruptionRequest = { kind: "direct_send" }) =>
    dispatchProtocolPayload<DialogueInterruptionResult>(
      "engine.dialogue",
      "dialogue_interrupt",
      { ...request },
      "turn",
    ),

  transcribeSpeech: (audio: number[]) =>
    dispatchProtocolCommand("engine.multimodal", "speech_transcribe", { audio }, "task").then(
      () => undefined,
    ),

  getDialogueHistory: (limit: number) =>
    dispatchProtocolPayload<unknown[]>("runtime.elaina", "settings_read", {
      scope: "dialogue_history",
      limit,
    }),

  listTasks: () =>
    dispatchProtocolPayload<TaskRecord[]>("runtime.elaina", "settings_read", {
      scope: "tasks",
    }),

  listActionPlans: () =>
    dispatchProtocolPayload<ActionPlan[]>("runtime.elaina", "settings_read", {
      scope: "action_plans",
    }),

  listSchedulerJobs: () =>
    dispatchProtocolPayload<SchedulerJob[]>("runtime.elaina", "settings_read", {
      scope: "scheduler_jobs",
    }),

  getSchedulerState: () =>
    dispatchProtocolPayload<SchedulerState>("runtime.elaina", "settings_read", {
      scope: "scheduler_state",
    }),

  getProactiveOs: () =>
    dispatchProtocolPayload<ProactiveOsSnapshot>("runtime.elaina", "settings_read", {
      scope: "proactive_os",
    }),

  getDiagnosticsBundle: () =>
    dispatchProtocolPayload<DiagnosticsBundle>("runtime.elaina", "settings_read", {
      scope: "diagnostics_bundle",
    }),

  getLifeState: () =>
    dispatchProtocolPayload<LifeStateSnapshot>("runtime.elaina", "settings_read", {
      scope: "life_state",
    }),

  getLifeNarrative: () =>
    dispatchProtocolPayload<LifeNarrativeSnapshot>("runtime.elaina", "settings_read", {
      scope: "life_narrative",
    }),

  getEnvironmentAwareness: () =>
    dispatchProtocolPayload<EnvironmentStateSnapshot>("runtime.elaina", "settings_read", {
      scope: "environment_awareness",
    }),

  setEnvironmentPermission: (granted: boolean) =>
    dispatchProtocolPayload<EnvironmentStateSnapshot>("runtime.elaina", "settings_write", {
      action: "set_environment_permission",
      granted,
    }),

  forceLifeTick: () =>
    dispatchProtocolPayload<EnvironmentStateSnapshot>("runtime.elaina", "settings_write", {
      action: "force_life_tick",
    }),

  resetLifeState: () =>
    dispatchProtocolPayload<{ success: boolean }>("runtime.elaina", "settings_write", {
      action: "reset_life_state",
      confirmation: "RESET_LIFE_STATE",
    }),

  readWorldArtifact: (path: string) =>
    dispatchProtocolPayload<{ artifacts: Array<{ path: string; kind: string; title: string; content: string }> }>(
      "runtime.elaina",
      "settings_read",
      {
        scope: "world_artifacts",
        paths: [path],
      }
    ),

  getInternalMonologue: (limit = 12, kind?: MonologueKind) =>
    dispatchProtocolPayload<InternalMonologueSnapshot>("runtime.elaina", "settings_read", {
      scope: "internal_monologue",
      limit,
      ...(kind ? { kind } : {}),
    }),

  getLifeIntents: (limit = 12) =>
    dispatchProtocolPayload<LifeIntentSnapshot>("runtime.elaina", "settings_read", {
      scope: "life_intents",
      limit,
    }),

  writeDiagnosticsBundle: () =>
    dispatchProtocolPayload<DiagnosticsWriteResult>("runtime.elaina", "settings_write", {
      action: "write_diagnostics_bundle",
    }),

  setProactiveMode: (mode: ProactiveModeId) =>
    dispatchProtocolPayload<ProactiveOsSnapshot>("runtime.elaina", "settings_write", {
      action: "set_proactive_mode",
      mode,
    }),

  runSchedulerJob: (id: string, execute: boolean = false) =>
    dispatchProtocolPayload<SchedulerRunResult>("runtime.elaina", "settings_write", {
      action: "run_scheduler_job",
      id,
      execute,
    }),

  enableSchedulerJob: (id: string) =>
    dispatchProtocolPayload<SchedulerJob>("runtime.elaina", "settings_write", {
      action: "enable_scheduler_job",
      id,
    }),

  disableSchedulerJob: (id: string) =>
    dispatchProtocolPayload<SchedulerJob>("runtime.elaina", "settings_write", {
      action: "disable_scheduler_job",
      id,
    }),

  tickScheduler: (tick: "startup" | "interval" | "idle" | "all" = "all", idleMinutes?: number) =>
    dispatchProtocolPayload<SchedulerTickResult>("runtime.elaina", "settings_write", {
      action: "tick_scheduler",
      tick,
      ...(idleMinutes === undefined ? {} : { idle_minutes: idleMinutes }),
    }),

  createTask: (payload: CreateTaskPayload) =>
    dispatchProtocolPayload<TaskRecord>("runtime.elaina", "settings_write", {
      action: "create_task",
      ...payload,
    } as Record<string, unknown>),

  getSecurityAuditLog: (limit: number = 80) =>
    dispatchProtocolPayload<SecurityAuditEntry[]>("runtime.elaina", "settings_read", {
      scope: "security_audit_log",
      limit,
    }),

  getSecurityGrants: () =>
    dispatchProtocolPayload<SecurityGrant[]>("runtime.elaina", "settings_read", {
      scope: "security_grants",
    }),

  grantSecurityCapability: (
    source: string,
    target: string,
    reason: string,
    scope: Record<string, unknown> = {},
    expiresAt?: string | null,
  ) =>
    dispatchProtocolPayload<SecurityGrant>("runtime.elaina", "settings_write", {
      action: "grant_security_capability",
      source,
      target,
      reason,
      scope_json: scope,
      expires_at: expiresAt ?? null,
    }),

  revokeSecurityCapability: (source: string, target: string) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "revoke_security_capability",
      source,
      target,
    }).then(() => undefined),

  sendCustomAgentMessage: (request: CustomAgentRequest) =>
    dispatchProtocolPayload<string>("engine.dialogue", "dialogue_custom_agent", {
      ...request,
    }),

  startSpeechSynthesisTracked: (
    text: string,
    mood: string,
    route: SpeechSynthesisRoute,
    voiceLanguage?: string,
    onPrepared?: (correlationId: string) => void,
  ) => startSpeechSynthesisDispatch(text, mood, route, voiceLanguage, onPrepared),

  lookupCachedSpeech: (candidates: { text: string; mood: string }[], language: string) =>
    dispatchProtocolPayload<{ cached: { index: number; wav_path: string }[] }>(
      "service.tts", "speech_synthesize", { candidates, language, cache_only: true }),

  prepareCachedSpeech: (
    text: string,
    mood: string,
    language: string,
    options?: {
      provider?: string;
      model?: string;
      refAudioPath?: string;
      style?: string;
    },
  ) =>
    dispatchProtocolPayload<{ wav_path: string }>(
      "service.tts",
      "speech_synthesize",
      {
        text,
        mood,
        language,
        ...(options?.provider ? { provider: options.provider } : {}),
        ...(options?.model ? { model: options.model } : {}),
        ...(options?.refAudioPath ? { ref_audio_path: options.refAudioPath } : {}),
        ...(options?.style ? { style: options.style } : {}),
      },
    ),

  cancelSpeech: (speechId: string, turnId?: string) =>
    dispatchProtocolCommand("engine.multimodal", "speech_cancel", {
      speech_id: speechId,
      ...(turnId ? { turn_id: turnId } : {}),
    }, "task").then(
      () => undefined,
    ),

  resolveInteractiveVoice: (partName: string, dialogueKey: string | undefined, intimacy: number) =>
    dispatchProtocolPayload<InteractiveVoiceResponse>(
      "capability.interactive_voice",
      "speech_interactive_voice",
      {
        part_name: partName,
        dialogue_key: dialogueKey ?? null,
        intimacy,
      },
    ),

  captureDesktop: (payload: DesktopCapturePayload) =>
    dispatchProtocolPayload<PathPayload>(
      "capability.desktop_capture",
      "desktop_capture",
      { ...payload },
    ).then((result) => result.path ?? ""),

  saveCameraFrame: (payload: CameraFramePayload) =>
    dispatchProtocolPayload<PathPayload>(
      "capability.camera_capture",
      "camera_capture",
      { ...payload },
    ).then((result) => result.path ?? ""),

  analyzeVision: (payload: VisionAnalyzePayload) =>
    dispatchProtocolCommand("engine.multimodal", "vision_analyze", { ...payload }, "task").then(
      () => undefined,
    ),

  updateWindowClickThrough: (
    objectId: string,
    visible: boolean,
    zIndex: number,
    bounds: Bounds | null,
    hitRegions: HitRegion[],
    pixelRatio = globalThis.devicePixelRatio || 1,
  ) =>
    dispatchProtocolCommand("window.main", "window_click_through_update", {
      object_id: objectId,
      visible,
      z_index: zIndex,
      bounds,
      hit_regions: hitRegions,
      css_pixel_ratio: pixelRatio,
    }).then(() => undefined),

  listCharacters: () =>
    dispatchProtocolPayload<CharacterCatalog>(
      "runtime.elaina",
      "settings_read",
      { scope: "characters" },
    ),

  switchCharacter: (characterId: string) =>
    dispatchProtocolPayload<{ success: boolean; active_character_id: string }>(
      "runtime.elaina",
      "settings_write",
      { action: "switch_character", character_id: characterId },
    ),

  getHitZones: () =>
    dispatchProtocolPayload<HitZoneDescriptor[]>(
      "runtime.elaina",
      "settings_read",
      { scope: "hit_zones" },
    ),

  getTtsExport: () => dispatchProtocolPayload<TtsExportStatus | null>("runtime.elaina", "settings_read", { scope: "tts_export" }),
  startTtsExport: (model: string) => dispatchProtocolPayload<TtsExportStatus>("runtime.elaina", "settings_write", { action: "start_tts_export", model }),
  cancelTtsExport: (job_id: string) => dispatchProtocolPayload<{ success: boolean }>("runtime.elaina", "settings_write", { action: "cancel_tts_export", job_id }),

  getTtsModels: () =>
    dispatchProtocolPayload<TtsModelCatalogEntry[]>(
      "runtime.elaina",
      "settings_read",
      { scope: "tts_models" },
    ),

  getFirstRunState: () =>
    dispatchProtocolPayload<{ completed: boolean; state_path: string; wizard_data: any }>(
      "runtime.elaina",
      "settings_read",
      { scope: "first_run_state" },
    ),

  completeFirstRun: (wizardData: Record<string, any>) =>
    dispatchProtocolPayload<{ success: boolean; state_path: string }>(
      "runtime.elaina",
      "settings_write",
      { action: "complete_first_run", wizard_data: wizardData },
    ),

  openWindow: (descriptor: ManagedWindowDescriptor) =>
    dispatchProtocolCommand("window.main", "window_open", { descriptor }).then(() => undefined),

  closeWindow: (id: ManagedWindowId) =>
    dispatchProtocolCommand("window.main", "window_close", { id }).then(() => undefined),

  closeElainaBrowser: () =>
    dispatchProtocolCommand("window.main", "window_close", { id: "browser.elaina" }).then(
      () => undefined,
    ),

  openElainaBrowser: ({ url, title }: ElainaBrowserOpenPayload) =>
    dispatchProtocolCommand("window.main", "window_open", {
      descriptor: {
        id: "browser.elaina",
        title: title || "Elaina 观测镜",
        url,
        width: 1180,
        height: 780,
        resizable: true,
        transparent: false,
        decorations: true,
        always_on_top: false,
      },
    }).then(() => undefined),

  // ── Social Account Agent ────────────────────────────────────

  listSocialAccounts: () =>
    dispatchProtocolPayload<{ accounts: unknown[]; platforms: unknown[] }>("runtime.elaina", "settings_read", {
      scope: "social_accounts",
    }),

  getSocialAccountInbox: (connectorId: string) =>
    dispatchProtocolPayload<unknown[]>("runtime.elaina", "settings_read", {
      scope: "social_account_inbox",
      connector_id: connectorId,
    }),

  getSocialAccountDrafts: (connectorId: string) =>
    dispatchProtocolPayload<unknown[]>("runtime.elaina", "settings_read", {
      scope: "social_account_drafts",
      connector_id: connectorId,
    }),

  getSocialAccountAudit: (connectorId: string) =>
    dispatchProtocolPayload<unknown[]>("runtime.elaina", "settings_read", {
      scope: "social_account_audit",
      connector_id: connectorId,
    }),

  approveSocialDraft: (draftId: string) =>
    dispatchProtocolPayload<unknown>("runtime.elaina", "settings_write", {
      action: "approve_social_draft",
      draft_id: draftId,
    }),

  rejectSocialDraft: (draftId: string, reason: string) =>
    dispatchProtocolPayload<unknown>("runtime.elaina", "settings_write", {
      action: "reject_social_draft",
      draft_id: draftId,
      reason,
    }),

  purgeSocialInbox: (connectorId: string) =>
    dispatchProtocolPayload<unknown>("runtime.elaina", "settings_write", {
      action: "purge_social_inbox",
      connector_id: connectorId,
    }),

  // ── Misc ────────────────────────────────────────────────────

  clearBrowserPageCache: () =>
    dispatchProtocolPayload<BrowserCacheClearResult>("runtime.elaina", "settings_write", {
      action: "clear_browser_page_cache",
    }),

  getMyLabel: () =>
    invoke<string>("get_my_label"),

  // ── Proactive visual-roast grant + capture dispatch ───────────────
  // The checkbox reflects the active scoped SecurityGrant; there is no
  // duplicate boolean in companion config. Capture always dispatches
  // through the backend's dedicated runtime-governed entry point so the
  // frontend never picks the command source.

  getProactiveVisualRoastGrant: () =>
    dispatchProtocolPayload<ProactiveVisualRoastGrantState>(
      "runtime.elaina",
      "settings_read",
      { scope: "proactive_visual_roast_grant" },
    ),

  setProactiveVisualRoastGrant: (enabled: boolean) =>
    dispatchProtocolPayload<ProactiveVisualRoastGrantResult>(
      "runtime.elaina",
      "settings_write",
      {
        action: "set_proactive_visual_roast_grant",
        enabled,
      },
    ),

  // Dispatch a governed proactive desktop capture. The backend fixes the
  // source (companion.proactive_visual_roast) and origin, so this takes no
  // arguments — the frontend cannot spoof the principal. Resolves to the
  // capture path on success.
  dispatchProactiveVisualRoastCapture: () =>
    dispatchProtocolPayload<ProactiveCaptureResult>(
      "runtime.elaina",
      "settings_write",
      { action: "dispatch_proactive_visual_roast_capture" },
    ),

  // Safe cache-scoped capture cleanup after terminal vision handling.
  // The backend rejects any path that does not resolve inside the
  // project capture cache.
  cleanupCapture: (path: string) =>
    dispatchProtocolPayload<{ success: boolean; path: string }>(
      "runtime.elaina",
      "settings_write",
      { action: "cleanup_capture", path },
    ),

  getAmbientPerception: () =>
    dispatchProtocolPayload<{
      closeEyes: boolean;
      currentPosture?: string;
      customBlacklist: string[];
      sharedContext: Record<string, unknown> | null;
      openThreads: Array<Record<string, unknown>>;
    }>("runtime.elaina", "settings_read", { scope: "ambient_perception" }),

  setCloseEyes: (enabled: boolean) =>
    dispatchProtocolPayload<{
      closeEyes: boolean;
      currentPosture?: string;
    }>("runtime.elaina", "settings_write", { action: "set_close_eyes", enabled }),

  updatePrivacyBlacklist: (blacklist: string[]) =>
    dispatchProtocolPayload<{
      closeEyes: boolean;
      customBlacklist: string[];
    }>("runtime.elaina", "settings_write", { action: "update_privacy_blacklist", blacklist }),

  dispatchGatedGlance: () =>
    dispatchProtocolPayload<ProactiveCaptureResult & { gatedGlance?: boolean }>(
      "runtime.elaina",
      "settings_write",
      { action: "dispatch_gated_glance" },
    ),

  // ── Surface B: Multimodal Visual Novel RP Theater ───────────────────
  getTheaterState: <T = unknown>() =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", { scope: "theater_state" }),

  getTheaterSession: <T = unknown>(sessionId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
      scope: "theater_session",
      session_id: sessionId,
    }),

  importTheaterCard: <T = unknown>(contentBase64: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_import_card",
      content_base64: contentBase64,
    }),

  deleteTheaterCard: (cardId: string) =>
    dispatchProtocolPayload<{ deleted: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_delete_card",
      card_id: cardId,
    }),

  createTheaterSession: <T = unknown>(
    cardId: string,
    title?: string,
    greetingIndex?: number,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_create_session",
      card_id: cardId,
      ...(title ? { title } : {}),
      ...(typeof greetingIndex === "number" ? { greeting_index: greetingIndex } : {}),
    }),

  updateTheaterCardVoice: <T = unknown>(
    cardId: string,
    voiceBinding: {
      provider?: string | null;
      model: string;
      language: string;
      speaker?: string | null;
      style?: string | null;
      refAudioPath?: string | null;
    } | null,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_card_voice",
      card_id: cardId,
      voice_binding: voiceBinding,
    }),

  manageTheaterAudioLease: (mode: "acquire" | "release", token?: number) =>
    dispatchProtocolPayload<{ token?: number; released?: boolean; activeSurface?: string | null }>(
      "runtime.elaina",
      "settings_write",
      {
        action: "theater_audio_lease",
        mode,
        ...(typeof token === "number" ? { token } : {}),
      },
    ),

  deleteTheaterSession: (sessionId: string) =>
    dispatchProtocolPayload<{ deleted: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_delete_session",
      session_id: sessionId,
    }),

  updateTheaterSettings: <T = unknown>(
    sessionId: string,
    opts: { memoryScope?: "isolated" | "companion_shared"; flowbackOptIn?: boolean },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_settings",
      session_id: sessionId,
      ...(opts.memoryScope !== undefined ? { memory_scope: opts.memoryScope } : {}),
      ...(opts.flowbackOptIn !== undefined ? { flowback_opt_in: opts.flowbackOptIn } : {}),
    }),

  rewindTheaterSession: <T = unknown>(sessionId: string, keepTurns: number) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_rewind",
      session_id: sessionId,
      keep_turns: keepTurns,
    }),

  sendTheaterTurn: <T = unknown>(sessionId: string, text: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_send_turn",
      session_id: sessionId,
      text,
    }),

  generateTheaterCg: <T = unknown>(sessionId: string, turnId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_generate_cg",
      session_id: sessionId,
      turn_id: turnId,
    }),

  prewarmTts: () => invoke<void>("prewarm_tts").catch(() => {}),
};
