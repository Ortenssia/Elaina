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
import type { ProviderConfig, RuntimeConfig, TtsServiceStatus, TtsProviderMatrixEntry } from "./tts";
import type { GlobalShortcutSnapshot } from "./globalShortcutTypes";

export interface SandboxMediaDiskCacheStats {
  entryCount: number;
  totalBytes: number;
  maxBytes: number;
  diskHits: number;
  diskMisses: number;
  imageEntries: number;
  fontEntries: number;
  mediaEntries: number;
  otherEntries: number;
  cacheDir: string;
}

export interface SandboxProxyCacheStats {
  ramBytes: number;
  ramEntries: number;
  disk: SandboxMediaDiskCacheStats | null;
}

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

export interface SkinCatalog {
  success: boolean;
  skins: SkinInfo[];
  current_skin: string;
}

export interface AvatarImportReport {
  success: boolean;
  character_id: string;
  avatar_id: string;
  display_name: string;
  skin_path: string;
  layer_count: number;
  variant_count: number;
  overwritten: boolean;
}

export interface NativeMascotStageSyncPayload {
  visible: boolean;
  css_left: number;
  css_top: number;
  css_width: number;
  css_height: number;
  css_pixel_ratio: number;
  viewport_css_width?: number;
  layout_path?: string;
  mood?: string;
  motion_group?: string;
  ambient_posture?: string;
  speech_text?: string;
  mouth_open?: number;
  mouth_form?: number;
  audio_active?: boolean;
  audio_wav_path?: string;
  audio_playback_nonce?: number;
  client_known_revision?: number;
  mount_epoch?: number;
}

export interface NativeMascotStageSyncReply {
  status: "supported" | "degraded" | "unsupported" | string;
  adapter_name: string;
  outfit_revision: number;
  mask_aspect: number;
  hit_rects?: [number, number, number, number][] | null;
  hit_part_rects?: [number, number, number, number, number][] | null;
  error?: string | null;
  presented_frames?: number;
  native_visible?: boolean;
  host_topmost_allowed?: boolean;
}

export interface MemoryCounts {
  dialogue_history: number;
  user_facts: number;
  episodic_milestones: number;
  world_book_total: number;
  world_book_custom: number;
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
  last_run_at?: string | null;
  created_at: string;
  updated_at: string;
}

export interface SchedulerRunResult {
  job: SchedulerJob;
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

// ── Proactive visual-roast opt-in + governed capture result types ────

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
  | "knowledge_search"
  | "render_resource_read"
  | "settings_read"
  | "settings_write"
  | "speech_interactive_voice"
  | "speech_service_status"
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

  wardrobeImportPackage: (archiveBase64: string, overwrite = true) =>
    dispatchProtocolPayload<AvatarImportReport>(
      "runtime.elaina",
      "settings_write",
      {
        action: "wardrobe_import_package",
        archive_base64: archiveBase64,
        overwrite,
      },
    ),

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

  getTtsProviderMatrix: () =>
    dispatchProtocolPayload<TtsProviderMatrixEntry[]>("service.tts", "speech_provider_matrix", {}),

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

  listSchedulerJobs: () =>
    dispatchProtocolPayload<SchedulerJob[]>("runtime.elaina", "settings_read", {
      scope: "scheduler_jobs",
    }),

  getSchedulerState: () =>
    dispatchProtocolPayload<SchedulerState>("runtime.elaina", "settings_read", {
      scope: "scheduler_state",
    }),

  getProactiveMode: () =>
    dispatchProtocolPayload<{ mode: ProactiveModeId }>("runtime.elaina", "settings_read", {
      scope: "proactive_mode",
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

  setProactiveMode: (mode: ProactiveModeId) =>
    dispatchProtocolPayload<{ mode: ProactiveModeId }>("runtime.elaina", "settings_write", {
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
      speed?: number;
      emoVector?: number[];
      emoAlpha?: number;
      emoAudioPath?: string;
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
        ...(typeof options?.speed === "number" && Number.isFinite(options.speed)
          ? { speed: options.speed }
          : {}),
        ...(Array.isArray(options?.emoVector) && options.emoVector.length === 8
          ? { emo_vector: options.emoVector }
          : {}),
        ...(typeof options?.emoAlpha === "number" && Number.isFinite(options.emoAlpha)
          ? { emo_alpha: options.emoAlpha }
          : {}),
        ...(options?.emoAudioPath ? { emo_audio_path: options.emoAudioPath } : {}),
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
  getTheaterState: <T = unknown>(opts?: { slim?: boolean; activeCardId?: string | null }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
      scope: "theater_state",
      ...(opts?.slim ? { slim: true } : {}),
      ...(opts?.activeCardId
        ? { activeCardId: opts.activeCardId, active_card_id: opts.activeCardId }
        : {}),
    }),
  getTheaterCard: <T = unknown>(cardId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
      scope: "theater_card",
      cardId,
      card_id: cardId,
    }),
  getTheaterPreset: <T = unknown>(presetId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
      scope: "theater_preset",
      presetId,
      preset_id: presetId,
    }),
  getTheaterWorldbook: <T = unknown>(worldbookId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
      scope: "theater_worldbook",
      worldbookId,
      worldbook_id: worldbookId,
    }),

  getTheaterTtsVoices: <T = unknown>() =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
      scope: "theater_tts_voices",
    }),

  getTheaterSyncStatus: <T = unknown>() =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
      scope: "theater_sync_status",
    }),

  pingTheaterSyncPeer: <T = unknown>(opts?: { lanUrl?: string; lanToken?: string }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
      scope: "theater_sync_ping",
      ...(opts?.lanUrl !== undefined ? { lanUrl: opts.lanUrl, lan_url: opts.lanUrl } : {}),
      ...(opts?.lanToken !== undefined
        ? { lanToken: opts.lanToken, lan_token: opts.lanToken }
        : {}),
    }),

  updateTheaterSyncConfig: <T = unknown>(patch: Record<string, unknown>) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_sync_config",
      ...patch,
    }),

  runTheaterSyncNow: <T = unknown>(payload: {
    target: "lan" | "webdav";
    lanUrl?: string;
    pairingToken?: string;
    includeAvatars?: boolean;
    includeApiKeys?: boolean;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_sync_now",
      target: payload.target,
      ...(payload.lanUrl !== undefined
        ? { lanUrl: payload.lanUrl, lan_url: payload.lanUrl }
        : {}),
      ...(payload.pairingToken !== undefined
        ? { pairingToken: payload.pairingToken, pairing_token: payload.pairingToken }
        : {}),
      ...(payload.includeAvatars !== undefined
        ? { includeAvatars: payload.includeAvatars, include_avatars: payload.includeAvatars }
        : {}),
      ...(payload.includeApiKeys !== undefined
        ? { includeApiKeys: payload.includeApiKeys, include_api_keys: payload.includeApiKeys }
        : {}),
    }),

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

  setTheaterCardRenderMode: <T = unknown>(
    cardId: string,
    renderMode: "auto" | "grimoire" | "tavern_compat",
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_set_card_render_mode",
      card_id: cardId,
      render_mode: renderMode,
    }),

  setTheaterCardPresetPref: <T = unknown>(
    cardId: string,
    presetId: string | null,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_set_card_preset_pref",
      card_id: cardId,
      preset_id: presetId,
    }),

  theaterSetCardPersonaPref: <T = unknown>(params: {
    cardId: string;
    personaId?: string | null;
    userNameOverride?: string | null;
    clear?: boolean;
    applyToSessionId?: string | null;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_set_card_persona_pref",
      cardId: params.cardId,
      card_id: params.cardId,
      ...(params.personaId !== undefined
        ? { personaId: params.personaId, persona_id: params.personaId }
        : {}),
      ...(params.userNameOverride !== undefined
        ? {
            userNameOverride: params.userNameOverride,
            user_name_override: params.userNameOverride,
          }
        : {}),
      ...(params.clear !== undefined ? { clear: params.clear } : {}),
      ...(params.applyToSessionId !== undefined
        ? {
            applyToSessionId: params.applyToSessionId,
            apply_to_session_id: params.applyToSessionId,
          }
        : {}),
    }),

  theaterUpdateWorldInference: <T = unknown>(params: {
    sessionId: string;
    enabled: boolean;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_world_inference",
      sessionId: params.sessionId,
      session_id: params.sessionId,
      enabled: params.enabled,
    }),

  theaterSetCardWorldRules: <T = unknown>(params: {
    cardId: string;
    rules: unknown[];
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_set_card_world_rules",
      cardId: params.cardId,
      card_id: params.cardId,
      rules: params.rules,
    }),

  theaterGetCardWorldLaws: async <T = unknown>(
    cardId: string,
    opts?: { sessionId?: string | null; budgetTier?: string | null },
  ): Promise<T> => {
    const commonPayload = {
      cardId,
      card_id: cardId,
      ...(opts?.sessionId ? { sessionId: opts.sessionId, session_id: opts.sessionId } : {}),
      ...(opts?.budgetTier ? { budgetTier: opts.budgetTier, budget_tier: opts.budgetTier } : {}),
    };
    try {
      return await dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
        scope: "theater_get_card_world_laws",
        ...commonPayload,
      });
    } catch (err) {
      const msg = String(err ?? "").toLowerCase();
      if (msg.includes("unsupported") || msg.includes("unknown")) {
        return dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
          action: "theater_get_card_world_laws",
          ...commonPayload,
        });
      }
      throw err;
    }
  },

  theaterDistillCardWorldLaws: <T = unknown>(params: {
    cardId: string;
    sessionId?: string | null;
    forceRefresh?: boolean;
    budgetTier?: string | null;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_distill_card_world_laws",
      cardId: params.cardId,
      card_id: params.cardId,
      ...(params.sessionId !== undefined && params.sessionId !== null
        ? { sessionId: params.sessionId, session_id: params.sessionId }
        : {}),
      ...(params.forceRefresh !== undefined
        ? { forceRefresh: params.forceRefresh, force_refresh: params.forceRefresh }
        : {}),
      ...(params.budgetTier !== undefined && params.budgetTier !== null
        ? { budgetTier: params.budgetTier, budget_tier: params.budgetTier }
        : {}),
    }),

  theaterSaveCardWorldLaws: <T = unknown>(params: {
    cardId: string;
    laws: unknown[];
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_save_card_world_laws",
      cardId: params.cardId,
      card_id: params.cardId,
      laws: params.laws,
    }),

  theaterGetResourceLedger: async <T = unknown>(sessionId: string): Promise<T> => {
    const commonPayload = {
      sessionId,
      session_id: sessionId,
    };
    try {
      return await dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
        scope: "theater_get_resource_ledger",
        ...commonPayload,
      });
    } catch (err) {
      const msg = String(err ?? "").toLowerCase();
      if (msg.includes("unsupported") || msg.includes("unknown")) {
        return dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
          action: "theater_get_resource_ledger",
          ...commonPayload,
        });
      }
      throw err;
    }
  },

  theaterApplyLedgerOp: <T = unknown>(params: {
    sessionId: string;
    receiptId: string;
    op: unknown;
    note?: string;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_apply_ledger_op",
      sessionId: params.sessionId,
      session_id: params.sessionId,
      receiptId: params.receiptId,
      receipt_id: params.receiptId,
      op: params.op,
      ...(params.note !== undefined ? { note: params.note } : {}),
    }),

  upsertTheaterResourceAccount: <T = unknown>(params: {
    sessionId: string;
    accountId?: string;
    label: string;
    unit: string;
    balance: number | { kind: "unknown" } | { kind: "known"; amount: number; scale?: number } | null;
    scale?: number;
    ownerActorId?: string | null;
    shortageThreshold?: number | null;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_upsert_resource_account",
      sessionId: params.sessionId,
      session_id: params.sessionId,
      ...(params.accountId ? { accountId: params.accountId, account_id: params.accountId } : {}),
      label: params.label,
      unit: params.unit,
      balance: params.balance,
      ...(params.scale !== undefined ? { scale: params.scale } : {}),
      ...(params.ownerActorId !== undefined
        ? { ownerActorId: params.ownerActorId, owner_actor_id: params.ownerActorId }
        : {}),
      ...(params.shortageThreshold !== undefined
        ? {
            shortageThreshold: params.shortageThreshold,
            shortage_threshold: params.shortageThreshold,
          }
        : {}),
    }),

  listTheaterCardGalleryFiles: <T = unknown>(cardId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
      scope: "theater_card_gallery_files",
      card_id: cardId,
    }),

  setTheaterCardGalleryDir: <T = unknown>(cardId: string, dirPath: string | null) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_set_card_gallery_dir",
      card_id: cardId,
      dir_path: dirPath,
    }),

  openTheaterCardGalleryDir: <T = unknown>(cardId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_open_card_gallery_dir",
      card_id: cardId,
    }),

  downloadTheaterCardGalleryImages: <T = unknown>(cardId: string, urls: string[]) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_download_card_gallery_images",
      card_id: cardId,
      urls,
    }),

  setTheaterTypographyGuide: <T = unknown>(enabled: boolean) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_set_typography_guide",
      enabled,
    }),

  updateTheaterSettings: <T = unknown>(
    sessionId: string,
    opts: {
      memoryScope?: "isolated" | "companion_shared";
      flowbackOptIn?: boolean;
      presetId?: string | null;
      worldbookIds?: string[];
      providerOverride?: string | null;
      modelOverride?: string | null;
      personaId?: string | null;
      userNameOverride?: string | null;
      authorNote?: string;
      authorNoteDepth?: number;
      authorNoteRole?: "system" | "user" | "assistant";
      sceneConstraints?: string[];
      storySummary?: string;
      compaction?: unknown;
      streamOutput?: boolean;
      drawing?: unknown;
      playMode?: "original" | "immersive" | "deep_sim";
      budgetTier?: "light" | "standard" | "deep";
      title?: string;
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_settings",
      session_id: sessionId,
      ...(opts.playMode !== undefined ? { playMode: opts.playMode, play_mode: opts.playMode } : {}),
      ...(opts.budgetTier !== undefined
        ? { budgetTier: opts.budgetTier, budget_tier: opts.budgetTier }
        : {}),
      ...(opts.memoryScope !== undefined ? { memory_scope: opts.memoryScope } : {}),
      ...(opts.flowbackOptIn !== undefined ? { flowback_opt_in: opts.flowbackOptIn } : {}),
      ...(opts.presetId !== undefined ? { preset_id: opts.presetId } : {}),
      ...(opts.worldbookIds !== undefined ? { worldbook_ids: opts.worldbookIds } : {}),
      ...(opts.providerOverride !== undefined ? { provider_override: opts.providerOverride } : {}),
      ...(opts.modelOverride !== undefined ? { model_override: opts.modelOverride } : {}),
      ...(opts.personaId !== undefined ? { persona_id: opts.personaId } : {}),
      ...(opts.userNameOverride !== undefined ? { user_name_override: opts.userNameOverride } : {}),
      ...(opts.authorNote !== undefined ? { author_note: opts.authorNote } : {}),
      ...(opts.authorNoteDepth !== undefined ? { author_note_depth: opts.authorNoteDepth } : {}),
      ...(opts.authorNoteRole !== undefined ? { author_note_role: opts.authorNoteRole } : {}),
      ...(opts.sceneConstraints !== undefined
        ? { scene_constraints: opts.sceneConstraints }
        : {}),
      ...(opts.storySummary !== undefined ? { story_summary: opts.storySummary } : {}),
      ...(opts.compaction !== undefined ? { compaction: opts.compaction } : {}),
      ...(opts.streamOutput !== undefined ? { stream_output: opts.streamOutput } : {}),
      ...(opts.drawing !== undefined ? { drawing: opts.drawing } : {}),
      ...(opts.title !== undefined ? { title: opts.title } : {}),
    }),

  saveTheaterPersona: <T = unknown>(persona: unknown) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_save_persona",
      persona,
    }),

  deleteTheaterPersona: (personaId: string) =>
    dispatchProtocolPayload<{ deleted: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_delete_persona",
      persona_id: personaId,
    }),

  setDefaultTheaterPersona: (personaId: string) =>
    dispatchProtocolPayload<{ defaultPersonaId: string }>("runtime.elaina", "settings_write", {
      action: "theater_set_default_persona",
      persona_id: personaId,
    }),

  summarizeTheaterSession: <T = unknown>(sessionId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_summarize_session",
      session_id: sessionId,
    }),

  archiveTheaterBatch: <T = unknown>(
    sessionId: string,
    opts?: { batchSize?: number; keepRecent?: number },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_archive_batch",
      session_id: sessionId,
      ...(opts?.batchSize !== undefined ? { batch_size: opts.batchSize } : {}),
      ...(opts?.keepRecent !== undefined ? { keep_recent: opts.keepRecent } : {}),
    }),

  consolidateTheaterChronicles: <T = unknown>(sessionId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_consolidate_chronicles",
      session_id: sessionId,
    }),

  updateTheaterChronicle: <T = unknown>(
    sessionId: string,
    chronicleId: string,
    opts: { title?: string; content?: string; hideCoveredTurns?: boolean; enabled?: boolean },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_chronicle",
      session_id: sessionId,
      chronicle_id: chronicleId,
      ...(opts.title !== undefined ? { title: opts.title } : {}),
      ...(opts.content !== undefined ? { content: opts.content } : {}),
      ...(opts.hideCoveredTurns !== undefined ? { hide_covered_turns: opts.hideCoveredTurns } : {}),
      ...(opts.enabled !== undefined ? { enabled: opts.enabled } : {}),
    }),

  deleteTheaterChronicle: <T = unknown>(sessionId: string, chronicleId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_delete_chronicle",
      session_id: sessionId,
      chronicle_id: chronicleId,
    }),

  promoteTheaterChronicleToWorldbook: <T = unknown>(
    sessionId: string,
    chronicleId: string,
    opts?: { entryName?: string; keys?: string[] },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_promote_chronicle_to_worldbook",
      session_id: sessionId,
      chronicle_id: chronicleId,
      ...(opts?.entryName !== undefined ? { entry_name: opts.entryName } : {}),
      ...(opts?.keys !== undefined ? { keys: opts.keys } : {}),
    }),

  saveTheaterPreset: <T = unknown>(preset: unknown) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_save_preset",
      preset,
    }),

  deleteTheaterPreset: (presetId: string) =>
    dispatchProtocolPayload<{ deleted: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_delete_preset",
      preset_id: presetId,
    }),

  setActiveTheaterPreset: (presetId: string) =>
    dispatchProtocolPayload<{ activePresetId: string }>("runtime.elaina", "settings_write", {
      action: "theater_set_active_preset",
      preset_id: presetId,
    }),

  importTheaterPreset: <T = unknown>(contentJson: string, name?: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_import_preset",
      content_json: contentJson,
      ...(name ? { name } : {}),
    }),

  exportTheaterPresetJson: (presetId: string) =>
    dispatchProtocolPayload<{ ok: boolean; filename: string; json: string }>(
      "runtime.elaina",
      "settings_write",
      {
        action: "theater_export_preset_json",
        presetId,
        preset_id: presetId,
      },
    ),

  saveTheaterWorldbook: <T = unknown>(worldbook: unknown) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_save_worldbook",
      worldbook,
    }),

  deleteTheaterWorldbook: (worldbookId: string) =>
    dispatchProtocolPayload<{ deleted: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_delete_worldbook",
      worldbook_id: worldbookId,
    }),

  importTheaterWorldbook: <T = unknown>(contentJson: string, name?: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_import_worldbook",
      content_json: contentJson,
      ...(name ? { name } : {}),
    }),

  exportTheaterWorldbook: (worldbookId: string) =>
    dispatchProtocolPayload<{ contentJson: string }>("runtime.elaina", "settings_write", {
      action: "theater_export_worldbook",
      worldbook_id: worldbookId,
    }),

  testTheaterWorldbook: <T = unknown>(worldbookId: string, sampleText: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_test_worldbook",
      worldbook_id: worldbookId,
      sample_text: sampleText,
    }),

  updateTheaterCardLorebook: <T = unknown>(cardId: string, entries: unknown[]) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_card_lorebook",
      card_id: cardId,
      entries,
    }),

  updateTheaterCardRegex: <T = unknown>(cardId: string, scripts: unknown[]) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_card_regex",
      card_id: cardId,
      scripts,
    }),

  saveTheaterRegexScript: <T = unknown>(script: unknown) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_save_regex_script",
      script,
    }),

  deleteTheaterRegexScript: (scriptId: string) =>
    dispatchProtocolPayload<{ deleted: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_delete_regex_script",
      script_id: scriptId,
    }),

  saveTheaterModelProfile: <T = unknown>(profile: unknown) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_save_model_profile",
      profile,
    }),

  deleteTheaterModelProfile: (profileId: string) =>
    dispatchProtocolPayload<{ removed: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_delete_model_profile",
      profile_id: profileId,
    }),

  previewTheaterPrompt: <T = unknown>(sessionId: string, text: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_preview_prompt",
      session_id: sessionId,
      text,
    }),

  rewindTheaterSession: <T = unknown>(sessionId: string, keepTurns: number) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_rewind",
      session_id: sessionId,
      keep_turns: keepTurns,
    }),

  getTheaterPresetStorage: (presetId: string) =>
    dispatchProtocolPayload<{ presetId: string; entries: Record<string, string> }>(
      "runtime.elaina",
      "settings_read",
      {
        scope: "theater_preset_storage",
        preset_id: presetId,
      },
    ),

  setTheaterPresetStorage: (presetId: string, entries: Record<string, string>) =>
    dispatchProtocolPayload<{ presetId: string; entries: Record<string, string> }>(
      "runtime.elaina",
      "settings_write",
      {
        action: "theater_set_preset_storage",
        preset_id: presetId,
        entries,
      },
    ),

  prepareTheaterTurn: <T = unknown>(params: {
    sessionId: string;
    mode?: "normal" | "regenerate" | "continue";
    text?: string;
    parentNodeId?: string | null;
    nodeId?: string | null;
    guidedInstruction?: string | null;
    attachments?: string[];
    extraD0Injections?: string[];
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_prepare_turn",
      session_id: params.sessionId,
      mode: params.mode ?? "normal",
      text: params.text ?? "",
      ...(params.parentNodeId !== undefined ? { parent_node_id: params.parentNodeId } : {}),
      ...(params.nodeId ? { node_id: params.nodeId } : {}),
      ...(params.guidedInstruction && params.guidedInstruction.trim()
        ? { guided_instruction: params.guidedInstruction.trim() }
        : {}),
      ...(params.attachments && params.attachments.length > 0
        ? { attachments: params.attachments }
        : {}),
      ...(params.extraD0Injections && params.extraD0Injections.length > 0
        ? { extra_d0_injections: params.extraD0Injections }
        : {}),
    }),

  finalizeTheaterTurn: <T = unknown>(params: {
    pendingToken: string;
    processedText: string;
    storageMutations?: Record<string, string | null>;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_finalize_turn",
      pending_token: params.pendingToken,
      processed_text: params.processedText,
      ...(params.storageMutations && Object.keys(params.storageMutations).length > 0
        ? { storage_mutations: params.storageMutations }
        : {}),
    }),

  sendTheaterTurn: <T = unknown>(
    sessionId: string,
    text: string,
    parentNodeId?: string | null,
    guidedInstruction?: string | null,
    opts?: {
      preparedRequest?: Record<string, unknown> | null;
      storageMutations?: Record<string, string | null>;
      chatMetadata?: Record<string, unknown>;
      deferOutputPreprocess?: boolean;
      prepareToken?: string;
      attachments?: string[];
      extraD0Injections?: string[];
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_send_turn",
      session_id: sessionId,
      text,
      ...(parentNodeId !== undefined ? { parent_node_id: parentNodeId } : {}),
      ...(guidedInstruction && guidedInstruction.trim()
        ? { guided_instruction: guidedInstruction.trim() }
        : {}),
      ...(opts?.preparedRequest ? { prepared_request: opts.preparedRequest } : {}),
      ...(opts?.storageMutations && Object.keys(opts.storageMutations).length > 0
        ? { storage_mutations: opts.storageMutations }
        : {}),
      ...(opts?.chatMetadata ? { chat_metadata: opts.chatMetadata } : {}),
      ...(opts?.deferOutputPreprocess ? { defer_output_preprocess: true } : {}),
      ...(opts?.prepareToken ? { prepare_token: opts.prepareToken } : {}),
      ...(opts?.attachments && opts.attachments.length > 0
        ? { attachments: opts.attachments }
        : {}),
      ...(opts?.extraD0Injections && opts.extraD0Injections.length > 0
        ? { extra_d0_injections: opts.extraD0Injections }
        : {}),
    }),

  impersonateTheaterReply: <T = unknown>(sessionId: string, hint?: string | null) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_impersonate",
      session_id: sessionId,
      ...(hint && hint.trim() ? { hint: hint.trim() } : {}),
    }),

  generateTheaterSparks: <T = unknown>(
    sessionId: string,
    opts?: { nodeId?: string | null; styleHint?: string | null },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_generate_sparks",
      session_id: sessionId,
      ...(opts?.nodeId ? { node_id: opts.nodeId } : {}),
      ...(opts?.styleHint && opts.styleHint.trim() ? { style_hint: opts.styleHint.trim() } : {}),
    }),

  updateTheaterMemoryTables: <T = unknown>(
    sessionId: string,
    opts: {
      tables?: unknown[];
      enabled?: boolean;
      autoExtract?: boolean;
      updateMode?: "sidecar" | "inline" | "manual";
      initDefault?: boolean;
      upgradeTemplate?: boolean;
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_memory_tables",
      session_id: sessionId,
      ...(opts.tables !== undefined ? { tables: opts.tables } : {}),
      ...(opts.enabled !== undefined ? { enabled: opts.enabled } : {}),
      ...(opts.autoExtract !== undefined ? { auto_extract: opts.autoExtract } : {}),
      ...(opts.updateMode !== undefined ? { update_mode: opts.updateMode } : {}),
      ...(opts.initDefault ? { init_default: true } : {}),
      ...(opts.upgradeTemplate ? { upgrade_template: true } : {}),
    }),

  refreshTheaterMemoryTables: <T = unknown>(sessionId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_refresh_memory_tables",
      session_id: sessionId,
    }),

  updateTheaterPersonaAnalyzer: <T = unknown>(payload: {
    sessionId: string;
    enabled?: boolean;
    config?: unknown;
    initDefault?: boolean;
    templateId?: string;
    importRubyJson?: string;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_persona_analyzer",
      sessionId: payload.sessionId,
      session_id: payload.sessionId,
      ...(payload.enabled !== undefined ? { enabled: payload.enabled } : {}),
      ...(payload.config !== undefined ? { config: payload.config } : {}),
      ...(payload.initDefault ? { initDefault: true, init_default: true } : {}),
      ...(payload.templateId !== undefined
        ? { templateId: payload.templateId, template_id: payload.templateId }
        : {}),
      ...(payload.importRubyJson !== undefined
        ? { importRubyJson: payload.importRubyJson, import_ruby_json: payload.importRubyJson }
        : {}),
    }),

  runTheaterPersonaAnalyzer: <T = unknown>(payload: {
    sessionId: string;
    taskId?: string;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_run_persona_analyzer",
      sessionId: payload.sessionId,
      session_id: payload.sessionId,
      ...(payload.taskId ? { taskId: payload.taskId, task_id: payload.taskId } : {}),
    }),

  updateTheaterPersonaDossierEntry: <T = unknown>(payload: {
    sessionId: string;
    entryId: string;
    title?: string;
    content?: string;
    group?: "active" | "history" | "pinned";
    enabled?: boolean;
    constant?: boolean;
    extraKeys?: string[];
    delete?: boolean;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_persona_dossier_entry",
      sessionId: payload.sessionId,
      session_id: payload.sessionId,
      entryId: payload.entryId,
      entry_id: payload.entryId,
      ...(payload.title !== undefined ? { title: payload.title } : {}),
      ...(payload.content !== undefined ? { content: payload.content } : {}),
      ...(payload.group !== undefined ? { group: payload.group } : {}),
      ...(payload.enabled !== undefined ? { enabled: payload.enabled } : {}),
      ...(payload.constant !== undefined ? { constant: payload.constant } : {}),
      ...(payload.extraKeys !== undefined
        ? { extraKeys: payload.extraKeys, extra_keys: payload.extraKeys }
        : {}),
      ...(payload.delete ? { delete: true } : {}),
    }),

  cancelTheaterPersonaAnalyzer: <T = unknown>(sessionId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_cancel_persona_analyzer",
      sessionId,
      session_id: sessionId,
    }),

  rubyReadTheater: <T = { found: boolean; key: string; content: string }>(
    sessionId: string,
    key: string,
    nodeId?: string | null,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_ruby_read",
      sessionId,
      session_id: sessionId,
      key,
      ...(nodeId ? { nodeId, node_id: nodeId } : {}),
    }),

  rubyRunTheater: <
    T = { ok: boolean; key: string; content: string; error?: string; session?: unknown },
  >(
    sessionId: string,
    task: string,
    nodeId?: string | null,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_ruby_run",
      sessionId,
      session_id: sessionId,
      task,
      ...(nodeId ? { nodeId, node_id: nodeId } : {}),
    }),

  theaterGetMindHistory: async <T = unknown>(params: {
    sessionId: string;
    leafId?: string;
    actorId?: string;
    directorMode?: boolean;
    cursor?: number;
    limit?: number;
  }): Promise<T> => {
    const commonPayload: Record<string, unknown> = {
      sessionId: params.sessionId,
      session_id: params.sessionId,
      ...(params.leafId ? { leafId: params.leafId, leaf_id: params.leafId } : {}),
      ...(params.actorId ? { actorId: params.actorId, actor_id: params.actorId } : {}),
      ...(params.directorMode !== undefined
        ? { directorMode: params.directorMode, director_mode: params.directorMode }
        : {}),
      ...(typeof params.cursor === "number" ? { cursor: params.cursor } : {}),
      ...(typeof params.limit === "number" ? { limit: params.limit } : {}),
    };
    try {
      return await dispatchProtocolPayload<T>("runtime.elaina", "settings_read", {
        scope: "theater_get_mind_history",
        ...commonPayload,
      });
    } catch (err) {
      const msg = String(err ?? "").toLowerCase();
      if (msg.includes("unsupported") || msg.includes("unknown")) {
        return dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
          action: "theater_get_mind_history",
          ...commonPayload,
        });
      }
      throw err;
    }
  },

  theaterReviewMindChange: <T = unknown>(params: {
    sessionId: string;
    leafId?: string;
    actorId: string;
    expectedRevision: number;
    targetId: string;
    action: string;
    editedText?: string;
    reason?: string;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_review_mind_change",
      sessionId: params.sessionId,
      session_id: params.sessionId,
      ...(params.leafId ? { leafId: params.leafId, leaf_id: params.leafId } : {}),
      actorId: params.actorId,
      actor_id: params.actorId,
      expectedRevision: params.expectedRevision,
      expected_revision: params.expectedRevision,
      targetId: params.targetId,
      target_id: params.targetId,
      reviewAction: params.action,
      review_action: params.action,
      ...(params.editedText !== undefined
        ? { editedText: params.editedText, edited_text: params.editedText }
        : {}),
      ...(params.reason !== undefined ? { reason: params.reason } : {}),
    }),

  updateTheaterUniversalStatus: <T = unknown>(payload: {
    sessionId: string;
    enabled?: boolean;
    theme?: "auto" | "modern" | "xianxia" | "fantasy";
    updateMode?: "sidecar" | "manual";
    providerOverride?: string | null;
    modelOverride?: string | null;
    injectD2Projection?: boolean;
    customMapImagePath?: string | null;
    perspectiveMode?: "omniscient" | "restricted_present";
    stateOverride?: unknown;
    nodeId?: string | null;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_universal_status",
      sessionId: payload.sessionId,
      session_id: payload.sessionId,
      ...(payload.enabled !== undefined ? { enabled: payload.enabled } : {}),
      ...(payload.theme !== undefined ? { theme: payload.theme } : {}),
      ...(payload.updateMode !== undefined
        ? { updateMode: payload.updateMode, update_mode: payload.updateMode }
        : {}),
      ...(payload.providerOverride !== undefined
        ? {
            providerOverride: payload.providerOverride,
            provider_override: payload.providerOverride,
          }
        : {}),
      ...(payload.modelOverride !== undefined
        ? { modelOverride: payload.modelOverride, model_override: payload.modelOverride }
        : {}),
      ...(payload.injectD2Projection !== undefined
        ? {
            injectD2Projection: payload.injectD2Projection,
            inject_d2_projection: payload.injectD2Projection,
          }
        : {}),
      ...(payload.customMapImagePath !== undefined
        ? {
            customMapImagePath: payload.customMapImagePath,
            custom_map_image_path: payload.customMapImagePath,
          }
        : {}),
      ...(payload.perspectiveMode !== undefined
        ? {
            perspectiveMode: payload.perspectiveMode,
            perspective_mode: payload.perspectiveMode,
          }
        : {}),
      ...(payload.stateOverride !== undefined
        ? { stateOverride: payload.stateOverride, state_override: payload.stateOverride }
        : {}),
      ...(payload.nodeId !== undefined
        ? { nodeId: payload.nodeId, node_id: payload.nodeId }
        : {}),
    }),

  runTheaterUniversalStatus: <T = unknown>(payload: {
    sessionId: string;
    nodeId?: string | null;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_run_universal_status",
      sessionId: payload.sessionId,
      session_id: payload.sessionId,
      ...(payload.nodeId
        ? {
            nodeId: payload.nodeId,
            node_id: payload.nodeId,
            targetNodeId: payload.nodeId,
            target_node_id: payload.nodeId,
          }
        : {}),
    }),

  saveTheaterCard: <T = unknown>(card: unknown, avatarBase64?: string | null) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_save_card",
      card,
      ...(avatarBase64 ? { avatar_base64: avatarBase64 } : {}),
    }),

  duplicateTheaterCard: <T = unknown>(cardId: string, newName?: string | null) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_duplicate_card",
      card_id: cardId,
      ...(newName && newName.trim() ? { new_name: newName.trim() } : {}),
    }),

  lintTheaterCard: <T = unknown>(card: unknown) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_lint_card",
      card,
    }),

  exportTheaterCard: <T = unknown>(card: unknown, format: "png" | "json_v3" | "json_v2") =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_export_card",
      card,
      format,
    }),

  chatTheaterCardCopilot: <T = unknown>(params: {
    card: unknown;
    history: Array<{ role: "user" | "assistant"; content: string }>;
    message: string;
    materialExcerpt?: string | null;
    providerOverride?: string | null;
    modelOverride?: string | null;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_copilot_chat",
      card: params.card,
      history: params.history,
      message: params.message,
      ...(params.materialExcerpt?.trim() ? { material_excerpt: params.materialExcerpt.trim() } : {}),
      ...(params.providerOverride?.trim()
        ? { provider_override: params.providerOverride.trim() }
        : {}),
      ...(params.modelOverride?.trim() ? { model_override: params.modelOverride.trim() } : {}),
    }),

  generateTheaterCardCover: <T = unknown>(cardId: string, prompt: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_generate_card_cover",
      card_id: cardId,
      prompt,
    }),

  exportTheaterCardWorkspace: <T = unknown>(card: unknown, directory: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_export_card_workspace",
      card,
      directory,
    }),

  importTheaterCardWorkspace: <T = unknown>(directory: string, cardId?: string | null) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_import_card_workspace",
      directory,
      ...(cardId ? { card_id: cardId } : {}),
    }),

  saveTheaterSubscription: <T = unknown>(subscription: unknown) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_save_subscription",
      subscription,
    }),

  deleteTheaterSubscription: (subscriptionId: string) =>
    dispatchProtocolPayload<{ deleted: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_delete_subscription",
      subscription_id: subscriptionId,
    }),

  checkTheaterSubscriptions: <T = unknown>(subscriptionId?: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_check_subscription",
      ...(subscriptionId ? { subscription_id: subscriptionId } : {}),
    }),

  applyTheaterSubscription: <T = unknown>(
    subscriptionId: string,
    opts?: { selectedKinds?: string[]; mergePolicy?: string },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_apply_subscription",
      subscription_id: subscriptionId,
      ...(opts?.selectedKinds ? { selected_kinds: opts.selectedKinds } : {}),
      ...(opts?.mergePolicy ? { merge_policy: opts.mergePolicy } : {}),
    }),

  listTheaterAssetBackups: <T = unknown>(assetKind: string, targetId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_list_asset_backups",
      asset_kind: assetKind,
      target_id: targetId,
    }),

  rollbackTheaterAsset: <T = unknown>(
    assetKind: string,
    targetId: string,
    backupId: string,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_rollback_asset",
      asset_kind: assetKind,
      target_id: targetId,
      backup_id: backupId,
    }),

  editTheaterNode: <T = unknown>(
    sessionId: string,
    nodeId: string,
    opts: { userInput?: string; displayText?: string; greetingIndex?: number },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_edit_node",
      session_id: sessionId,
      node_id: nodeId,
      ...(opts.userInput !== undefined ? { user_input: opts.userInput } : {}),
      ...(opts.displayText !== undefined ? { display_text: opts.displayText } : {}),
      ...(opts.greetingIndex !== undefined ? { greeting_index: opts.greetingIndex } : {}),
    }),

  selectTheaterNode: <T = unknown>(
    sessionId: string,
    nodeId: string,
    followLatestDescendant = true,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_select_node",
      session_id: sessionId,
      node_id: nodeId,
      follow_latest_descendant: followLatestDescendant,
    }),

  deleteTheaterNode: <T = unknown>(
    sessionId: string,
    nodeId: string,
    mode: "prune" | "single" = "prune",
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_delete_node",
      session_id: sessionId,
      node_id: nodeId,
      mode,
    }),

  forkTheaterSession: <T = unknown>(
    sessionId: string,
    nodeId: string,
    title?: string | null,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_fork_session",
      session_id: sessionId,
      node_id: nodeId,
      ...(title && title.trim() ? { new_title: title.trim() } : {}),
    }),

  exportTheaterSessionJsonl: <T = unknown>(sessionId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_export_jsonl",
      session_id: sessionId,
    }),

  importTheaterSessionJsonl: <T = unknown>(
    cardId: string,
    jsonlContent: string,
    title?: string | null,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_import_jsonl",
      card_id: cardId,
      jsonl_content: jsonlContent,
      ...(title && title.trim() ? { title: title.trim() } : {}),
    }),

  exportTheaterSessionLightNovel: <T = unknown>(
    sessionId: string,
    format: "markdown" | "html" = "markdown",
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_export_light_novel",
      session_id: sessionId,
      format,
    }),

  updateTheaterSessionCast: <T = unknown>(
    sessionId: string,
    payload: {
      guestCardIds?: string[];
      speakerVoiceMap?: Record<string, string>;
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_session_cast",
      session_id: sessionId,
      ...(payload.guestCardIds !== undefined ? { guest_card_ids: payload.guestCardIds } : {}),
      ...(payload.speakerVoiceMap !== undefined
        ? { speaker_voice_map: payload.speakerVoiceMap }
        : {}),
    }),

  regenerateTheaterNode: <T = unknown>(
    sessionId: string,
    nodeId: string,
    opts?: {
      guidedInstruction?: string | null;
      preparedRequest?: Record<string, unknown> | null;
      storageMutations?: Record<string, string | null>;
      chatMetadata?: Record<string, unknown>;
      deferOutputPreprocess?: boolean;
      prepareToken?: string;
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_regenerate_node",
      session_id: sessionId,
      node_id: nodeId,
      ...(opts?.guidedInstruction && opts.guidedInstruction.trim()
        ? { guided_instruction: opts.guidedInstruction.trim() }
        : {}),
      ...(opts?.preparedRequest ? { prepared_request: opts.preparedRequest } : {}),
      ...(opts?.storageMutations && Object.keys(opts.storageMutations).length > 0
        ? { storage_mutations: opts.storageMutations }
        : {}),
      ...(opts?.chatMetadata ? { chat_metadata: opts.chatMetadata } : {}),
      ...(opts?.deferOutputPreprocess ? { defer_output_preprocess: true } : {}),
      ...(opts?.prepareToken ? { prepare_token: opts.prepareToken } : {}),
    }),

  continueTheaterNode: <T = unknown>(
    sessionId: string,
    nodeId: string,
    opts?: {
      guidedInstruction?: string | null;
      preparedRequest?: Record<string, unknown> | null;
      storageMutations?: Record<string, string | null>;
      chatMetadata?: Record<string, unknown>;
      deferOutputPreprocess?: boolean;
      prepareToken?: string;
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_continue_node",
      session_id: sessionId,
      node_id: nodeId,
      ...(opts?.guidedInstruction && opts.guidedInstruction.trim()
        ? { guided_instruction: opts.guidedInstruction.trim() }
        : {}),
      ...(opts?.preparedRequest ? { prepared_request: opts.preparedRequest } : {}),
      ...(opts?.storageMutations && Object.keys(opts.storageMutations).length > 0
        ? { storage_mutations: opts.storageMutations }
        : {}),
      ...(opts?.chatMetadata ? { chat_metadata: opts.chatMetadata } : {}),
      ...(opts?.deferOutputPreprocess ? { defer_output_preprocess: true } : {}),
      ...(opts?.prepareToken ? { prepare_token: opts.prepareToken } : {}),
    }),

  cancelTheaterTurn: (sessionId: string) =>
    dispatchProtocolPayload<{ cancelled: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_cancel_turn",
      session_id: sessionId,
    }),

  updateTheaterStatData: <T = unknown>(
    sessionId: string,
    statData: Record<string, unknown>,
    opts?: { nodeId?: string | null; merge?: boolean },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_update_stat_data",
      session_id: sessionId,
      ...(opts?.nodeId ? { node_id: opts.nodeId } : {}),
      stat_data: statData,
      merge: opts?.merge ?? false,
    }),

  draftTheaterCgPrompt: <T = unknown>(
    sessionId: string,
    turnId: string,
    opts?: {
      promptTemplate?: string;
      stylePrefix?: string;
      customDistillPrompt?: string;
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_draft_cg_prompt",
      session_id: sessionId,
      turn_id: turnId,
      ...(opts?.promptTemplate ? { prompt_template: opts.promptTemplate } : {}),
      ...(opts?.stylePrefix !== undefined ? { style_prefix: opts.stylePrefix } : {}),
      ...(opts?.customDistillPrompt !== undefined
        ? { custom_distill_prompt: opts.customDistillPrompt }
        : {}),
    }),

  flushTheaterCatalog: () =>
    dispatchProtocolPayload<{ flushed: boolean }>("runtime.elaina", "settings_write", {
      action: "theater_flush_catalog",
    }),

  theaterBridgeVariablesBatch: <T = unknown>(sessionId: string, ops: unknown[]) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_bridge_variables_batch",
      session_id: sessionId,
      ops,
    }),

  theaterBridgeMessagesBatch: <T = unknown>(sessionId: string, ops: unknown[]) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_bridge_messages_batch",
      session_id: sessionId,
      ops,
    }),

  theaterBridgeLorebookBatch: <T = unknown>(sessionId: string, ops: unknown[]) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_bridge_lorebook_batch",
      session_id: sessionId,
      ops,
    }),

  theaterBridgeGenerateRaw: <T = unknown>(
    sessionId: string,
    options: Record<string, unknown>,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_bridge_generate_raw",
      session_id: sessionId,
      options,
    }),

  theaterBridgeUpdatePreset: <T = unknown>(
    sessionId: string,
    presetName: string | undefined,
    preset: Record<string, unknown>,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_bridge_update_preset",
      session_id: sessionId,
      preset_name: presetName,
      preset,
    }),

  theaterBridgeUpdateRegexes: <T = unknown>(
    sessionId: string,
    regexes: Array<Record<string, unknown>>,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_bridge_update_regexes",
      session_id: sessionId,
      regexes,
    }),

  executeTheaterSlash: <T = unknown>(
    sessionId: string,
    command: string,
    executeGeneration = false,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_slash_execute",
      session_id: sessionId,
      command,
      execute_generation: executeGeneration,
    }),

  generateTheaterCg: <T = unknown>(
    sessionId: string,
    turnId: string,
    opts?: {
      prompt?: string;
      negativePrompt?: string;
      force?: boolean;
      size?: string;
      quality?: string;
      provider?: string | null;
      model?: string | null;
      comfyWorkflowId?: string | null;
      useCardReference?: boolean;
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_generate_cg",
      session_id: sessionId,
      turn_id: turnId,
      ...(opts?.prompt !== undefined ? { prompt: opts.prompt } : {}),
      ...(opts?.negativePrompt !== undefined ? { negative_prompt: opts.negativePrompt } : {}),
      ...(opts?.force !== undefined ? { force: opts.force } : {}),
      ...(opts?.size !== undefined ? { size: opts.size } : {}),
      ...(opts?.quality !== undefined ? { quality: opts.quality } : {}),
      ...(opts?.provider ? { provider: opts.provider } : {}),
      ...(opts?.model ? { model: opts.model } : {}),
      ...(opts?.comfyWorkflowId ? { comfy_workflow_id: opts.comfyWorkflowId } : {}),
      ...(opts?.useCardReference !== undefined ? { use_card_reference: opts.useCardReference } : {}),
    }),

  listTheaterComfyWorkflows: <T = unknown>() =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_list_comfy_workflows",
    }),

  importTheaterComfyWorkflow: <T = unknown>(payload: {
    name: string;
    description?: string;
    rawJson?: string;
    starterTemplate?: "anima3";
    workflowId?: string;
    autoMap?: boolean;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_import_comfy_workflow",
      name: payload.name,
      ...(payload.description !== undefined ? { description: payload.description } : {}),
      ...(payload.rawJson !== undefined ? { raw_json: payload.rawJson } : {}),
      ...(payload.starterTemplate ? { starter_template: payload.starterTemplate } : {}),
      ...(payload.workflowId ? { workflow_id: payload.workflowId } : {}),
      ...(payload.autoMap !== undefined ? { auto_map: payload.autoMap } : {}),
    }),

  deleteTheaterComfyWorkflow: <T = unknown>(workflowId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_delete_comfy_workflow",
      workflow_id: workflowId,
    }),

  probeTheaterComfyUi: <T = unknown>(payload: { provider?: string; baseUrl?: string }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_probe_comfyui",
      ...(payload.provider ? { provider: payload.provider } : {}),
      ...(payload.baseUrl ? { base_url: payload.baseUrl } : {}),
    }),

  listTheaterChatu8Presets: <T = unknown>() =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_list_chatu8_presets",
    }),

  importTheaterChatu8Preset: <T = unknown>(payload: {
    rawJson: string;
    name?: string;
    presetId?: string;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_import_chatu8_preset",
      raw_json: payload.rawJson,
      ...(payload.name ? { name: payload.name } : {}),
      ...(payload.presetId ? { preset_id: payload.presetId } : {}),
    }),

  deleteTheaterChatu8Preset: <T = unknown>(presetId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_delete_chatu8_preset",
      preset_id: presetId,
    }),

  planTheaterInlineIllustrations: <T = unknown>(
    sessionId: string,
    turnId: string,
    opts?: {
      presetId?: string;
      imageCount?: number;
      userRequirement?: string;
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_plan_inline_illustrations",
      session_id: sessionId,
      turn_id: turnId,
      ...(opts?.presetId ? { preset_id: opts.presetId } : {}),
      ...(opts?.imageCount ? { image_count: opts.imageCount } : {}),
      ...(opts?.userRequirement ? { user_requirement: opts.userRequirement } : {}),
    }),

  renderTheaterInlineIllustration: <T = unknown>(
    sessionId: string,
    turnId: string,
    illustrationId: string,
    opts?: {
      prompt?: string;
      negativePrompt?: string;
      force?: boolean;
      size?: string;
      quality?: string;
      provider?: string | null;
      model?: string | null;
      comfyWorkflowId?: string | null;
      useCardReference?: boolean;
    },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_render_inline_illustration",
      session_id: sessionId,
      turn_id: turnId,
      illustration_id: illustrationId,
      ...(opts?.prompt !== undefined ? { prompt: opts.prompt } : {}),
      ...(opts?.negativePrompt !== undefined ? { negative_prompt: opts.negativePrompt } : {}),
      ...(opts?.force !== undefined ? { force: opts.force } : {}),
      ...(opts?.size !== undefined ? { size: opts.size } : {}),
      ...(opts?.quality !== undefined ? { quality: opts.quality } : {}),
      ...(opts?.provider ? { provider: opts.provider } : {}),
      ...(opts?.model ? { model: opts.model } : {}),
      ...(opts?.comfyWorkflowId ? { comfy_workflow_id: opts.comfyWorkflowId } : {}),
      ...(opts?.useCardReference !== undefined ? { use_card_reference: opts.useCardReference } : {}),
    }),

  deleteTheaterInlineIllustration: <T = unknown>(
    sessionId: string,
    turnId: string,
    illustrationId: string,
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_delete_inline_illustration",
      session_id: sessionId,
      turn_id: turnId,
      illustration_id: illustrationId,
    }),

  extractTheaterVisualDna: <T = unknown>(sessionId: string) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_extract_visual_dna",
      session_id: sessionId,
    }),

  getTheaterColabState: <T = unknown>() =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_colab_get_state",
    }),

  saveTheaterColabConfig: <T = unknown>(
    config: Record<string, unknown>,
    opts?: { clearHfToken?: boolean },
  ) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_colab_save_config",
      config,
      ...(opts?.clearHfToken ? { clear_hf_token: true } : {}),
    }),

  refreshTheaterColabAccounts: <T = unknown>() =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_colab_refresh_accounts",
    }),

  startTheaterColabGrab: <T = unknown>() =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_colab_start_grab",
    }),

  cancelTheaterColabGrab: <T = unknown>() =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_colab_cancel_grab",
    }),

  attachTheaterColabSession: <T = unknown>(payload: {
    command: string;
    account?: string;
    sessionName: string;
    gpu?: string;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_colab_attach_session",
      command: payload.command,
      ...(payload.account ? { account: payload.account } : {}),
      session_name: payload.sessionName,
      ...(payload.gpu ? { gpu: payload.gpu } : {}),
    }),

  stopTheaterColab: <T = unknown>(opts?: {
    stopRemoteVm?: boolean;
    command?: string;
    sessionName?: string;
  }) =>
    dispatchProtocolPayload<T>("runtime.elaina", "settings_write", {
      action: "theater_colab_stop",
      ...(opts?.stopRemoteVm !== undefined ? { stop_remote_vm: opts.stopRemoteVm } : {}),
      ...(opts?.command ? { command: opts.command } : {}),
      ...(opts?.sessionName ? { session_name: opts.sessionName } : {}),
    }),

  prewarmTts: () => invoke<void>("prewarm_tts").catch(() => {}),

  syncNativeMascotStage: (payload: NativeMascotStageSyncPayload) =>
    invoke<NativeMascotStageSyncReply>("native_mascot_stage_sync", { payload }),

  hideNativeMascotStage: (mountEpoch?: number) =>
    invoke<void>(
      "native_mascot_stage_hide",
      mountEpoch !== undefined ? { mountEpoch } : undefined,
    ).catch(() => {}),

  notifyTheaterTurnReady: (payload: {
    card_name: string;
    preview_text: string;
    action_kind?: "send" | "regenerate" | "continue";
    cover_path?: string | null;
    force_show?: boolean;
    is_error?: boolean;
  }) =>
    invoke<{ shown: boolean; reason: string }>("notify_theater_turn_ready", { payload }),

  getPointerPosition: () =>
    dispatchProtocolPayload<[number, number]>("window.main", "pointer_position_read", {}),

  migrateCompanionToMonitor: (request: {
    monitor_name?: string;
    screen_x?: number;
    screen_y?: number;
    origin_x?: number;
    origin_y?: number;
    cycle_next?: boolean;
    maximize?: boolean;
  }) =>
    invoke<{
      moved: boolean;
      monitor: {
        name: string | null;
        x: number;
        y: number;
        width: number;
        height: number;
        work_x: number;
        work_y: number;
        work_width: number;
        work_height: number;
        scale_factor: number;
      };
      monitor_count: number;
    }>("migrate_companion_to_monitor", { request }),

  purgeSandboxProxyCache: (opts?: { includeDisk?: boolean }) =>
    invoke<number>("sandbox_purge_proxy_cache", {
      includeDisk: opts?.includeDisk ?? false,
    }).catch(() => 0),

  getSandboxProxyCacheStats: () =>
    invoke<SandboxProxyCacheStats | null>("sandbox_proxy_cache_stats").catch(() => null),
};
