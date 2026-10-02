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
import type { ProviderConfig, StardustConfig, ConversationDirectorSettings, RuntimeConfig, TtsActivationResult, TtsServiceStatus, TtsProviderMatrixEntry, TtsModelCatalogEntry } from "./tts";
import type { StardustChatAccepted, StardustChatPurpose, StardustChatSendRequest, StardustChatSettings, StardustChatThread, StardustChatThreadSummary } from "./stardustChatTypes";
import type { StardustKnowledgeRecord, StardustKnowledgeSearch, StardustKnowledgeSummary, StardustResourceContent, StardustResourceRecord, StardustResourceRef, StardustResourceSummary } from "./stardustResourceTypes";
import type { StardustDrawingImage, StardustDrawingJob, StardustDrawingRequest } from "./stardustDrawingTypes";
import type { StardustChatWorkspaceCatalog, StardustDrawingWorkspaceCatalog, StardustChatExportFormat, StardustExportData, StardustSaveResult } from "./stardustWorkspaceTypes";
import type { StardustAgentAssistant, StardustAgentAssistantDraft, StardustAgentStartRequest, StardustAgentTask, StardustAgentToolInfo } from "./stardustAgentTypes";
import type { StardustCodeCatalogEntry, StardustCodeCustomRegisterRequest, StardustCodeHistoryPage, StardustCodeInstallRequest, StardustCodePermissionAnswer, StardustCodePlugin, StardustCodePluginSaveRequest, StardustCodeRuntimeDiscovery, StardustCodeRuntimeSelection, StardustCodeSendRequest, StardustCodeSession, StardustCodeSessionSummary, StardustCodeStartRequest, StardustCodeWorkspace, StardustCodeWorkspaceRequest } from "./stardustCodeTypes";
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

export interface ModelCatalogRefreshResult extends ModelCatalogSnapshot {
  refreshed?: ModelCatalogProvider[];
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
  conversation?: {
    sessionId: string;
    alternativeOfTurnId?: string;
  };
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

export interface ConversationBeat {
  schemaId: string;
  sequence: number;
  narrationZh: string;
  speechZh: string;
  speech: string;
  speechLanguage: string;
  emotion: string;
  motion: string;
  pauseAfterMs: number;
  finalBeat: boolean;
}

export interface ConversationAlternativeState {
  id: string;
  turnId: string;
  userInput: string;
  beats: ConversationBeat[];
  selected: boolean;
  createdAt: string;
}

export interface ConversationBranchState {
  id: string;
  parentBranchId?: string | null;
  forkTurnId?: string | null;
  selectedAlternativeIds: string[];
  createdAt: string;
}

export interface ConversationImportedCharacterCardState {
  id: string;
  name: string;
  description: string;
  personality: string;
  scenario: string;
  firstMessage: string;
  alternateGreetings: string[];
  styleExamples: Array<{
    id: string;
    tags: string[];
    user: string;
    character: string;
    reviewed: boolean;
  }>;
  worldBook: Array<{
    key: string;
    secondaryKeys: string[];
    content: string;
    priority: number;
    enabled: boolean;
  }>;
  systemPrompt: string;
  postHistoryInstructions: string;
  promptInstructionsReviewed: boolean;
  quarantinedFields: string[];
  reviewed: boolean;
}

export interface ConversationSessionState {
  id: string;
  director: ConversationDirectorSettings;
  scene: Record<string, unknown>;
  activeCharacterId: string;
  activeBranchId: string;
  branches: ConversationBranchState[];
  alternatives: ConversationAlternativeState[];
  importedCards: ConversationImportedCharacterCardState[];
  lastPromptTrace?: Record<string, unknown> | null;
  updatedAt?: string;
}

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

export interface UpdateTaskPayload {
  id: string;
  title?: string;
  priority?: number;
  schedule?: string | null;
  status?: TaskStatus;
  required_capabilities?: string[];
  memory_context?: unknown;
  last_error?: string | null;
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

export interface WeatherConditions {
  temperature: number;
  humidity: number;
  weather_code: number;
  weather_description: string;
  wind_speed: number;
  queried_at: string;
}

export interface LumosTaskQueueSummary {
  total: number;
  pending: number;
  running: number;
  done: number;
  failed: number;
  items: LumosTaskQueueItem[];
}

export interface LumosTaskQueueItem {
  id: string;
  kind: "diary_generation" | "narration_synthesis";
  day_number: number;
  date: string;
  status: "pending" | "running" | "done" | "failed";
  retry_count: number;
  max_retries: number;
  last_error?: string | null;
  created_at: string;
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

export interface V3TransitionStage {
  id: string;
  title: string;
  goal: string;
  required_outcomes: string[];
  exit_gate: string[];
}

export interface V3CapabilityTrack {
  id: string;
  title: string;
  owner_surface: string;
  status: string;
  next_entry_point: string;
}

export interface V3ReleaseGate {
  id: string;
  required_commands: string[];
  runtime_scopes: string[];
  protocol_commands: string[];
  soak_targets: string[];
}

export interface V3TransitionFramework {
  version: string;
  target: string;
  current_baseline: string;
  stages: V3TransitionStage[];
  capability_tracks: V3CapabilityTrack[];
  release_gate: V3ReleaseGate;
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

export interface V3ReleaseGateSnapshot {
  version: string;
  target: string;
  ready: boolean;
  generated_at: string;
  profile_catalog: {
    active_character_id: string;
    character_count: number;
    profiles: CharacterSummary[];
    profile_management_surface: string[];
  };
  installer_update: {
    app_id: string;
    channel: string;
    update_policy: string;
    update_manifest_path: string;
    required_pre_update_steps: string[];
    required_post_update_checks: string[];
  };
  backup_restore: {
    checkpoint_dir: string;
    backup_scopes: string[];
    restore_order: string[];
    smoke_manifest: string[];
  };
  release_evidence: {
    evidence_dir: string;
    required_commands: string[];
    runtime_scopes: string[];
    soak_targets: string[];
  };
  final_checks: Array<{ id: string; ok: boolean; details: unknown }>;
}

export interface V3ReleaseEvidenceWriteResult {
  success: boolean;
  path: string;
  snapshot: V3ReleaseGateSnapshot;
}

export interface PluginInvokePayload {
  target: string;
  payload?: Record<string, unknown>;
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

export type CodingAgentAdapter = "fake" | "codex" | "claude_code" | string;

export type CodingAgentSessionStatus =
  | "planned"
  | "starting"
  | "running"
  | "waiting_approval"
  | "finished"
  | "failed"
  | "cancelled"
  | "archived"
  | string;

export interface CodingAgentSession {
  schema_version: number;
  session_id: string;
  adapter: CodingAgentAdapter;
  status: CodingAgentSessionStatus;
  workspace_root: string;
  worktree_path?: string | null;
  worktree_branch?: string | null;
  task_id?: string | null;
  plan_id?: string | null;
  user_request_id?: string | null;
  current_step?: string | null;
  pending_approval?: unknown | null;
  terminal_cause?: unknown | null;
  pid?: number | null;
  exit_code?: number | null;
  last_stderr_tail?: string | null;
  last_control_result?: unknown | null;
  started_at?: string | null;
  updated_at: string;
  last_heartbeat?: string | null;
}

export interface CodingAgentSessionList {
  version: "coding-agent-sessions-v1" | string;
  enabled: boolean;
  sessions: CodingAgentSession[];
  total: number;
  diagnostics: string[];
}

export interface CodingAgentSessionDetail {
  version: "coding-agent-session-v1" | string;
  session?: CodingAgentSession | null;
  log_tail?: string | null;
  diff_summary?: string | null;
  diagnostics: string[];
}

export interface CodingAgentReadSessionsOptions {
  limit?: number;
  includeArchived?: boolean;
}

export interface CodingAgentStartSessionPayload {
  adapter: CodingAgentAdapter;
  goal: string;
  workspaceRoot?: string;
  approvalPolicy?: "ask_before_mutation" | "auto_approve_safe" | string;
  networkRequired?: boolean;
  networkPurpose?: string | null;
}

export interface CodingAgentCommandStatus {
  session_id: string;
  adapter?: CodingAgentAdapter;
  status?: CodingAgentSessionStatus;
  action_status?: string;
  approval_id?: string;
  granted?: boolean;
  action_kind?: string;
  control_result?: unknown | null;
}

export interface CodingAgentDiffSummary {
  changed_files: string[];
  diff_text: string;
  diff_truncated: boolean;
  file_count: number;
  shortstat?: string | null;
}

export interface CodingAgentArtifactsResult {
  artifacts: string[];
}

export type CodingAgentApprovalKind =
  | "start_session"
  | "merge_to_base"
  | "commit"
  | "push"
  | "reset"
  | "delete"
  | "dependency_install"
  | "dangerous_command";

export interface CodingAgentApproveStepPayload {
  sessionId: string;
  adapter: CodingAgentAdapter;
  approvalId: string;
  granted: boolean;
  actionKind: CodingAgentApprovalKind;
  workspaceRoot: string;
  note?: string;
  context?: unknown;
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
  | "coding_agent_read_status"
  | "coding_agent_read_log_tail"
  | "coding_agent_start_session"
  | "coding_agent_send_message"
  | "coding_agent_cancel_session"
  | "coding_agent_collect_diff"
  | "coding_agent_collect_artifacts"
  | "coding_agent_approve_step"
  | "coding_agent_discard_session"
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
  if (options.turnContext?.conversation) {
    payload.owner = "stardust";
    payload.subsystem = "conversation";
  }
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
    target: options.turnContext?.conversation ? "engine.stardust.conversation" : "engine.dialogue",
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

const completeStardustSave = (result: StardustSaveResult | { status: "unsupported"; data: StardustExportData }, sourceId: string, expectedRevision?: number): StardustSaveResult => {
  if ((result.status === "saved" && result.path) || result.status === "cancelled" || result.status === "downloaded") return result as StardustSaveResult;
  if (result.status !== "unsupported" || !result.data) throw new Error("导出适配器未返回有效的保存结果。");
  const data = result.data;
  if (data.sourceId !== sourceId || (expectedRevision !== undefined && data.sourceRevision !== expectedRevision)) throw new Error("导出来源或版本不匹配，请重新读取记录。");
  if (!data.filename || /[\\/\u0000-\u001f]/.test(data.filename) || data.base64.length > 48 * 1024 * 1024) throw new Error("导出文件数据无效或超过大小限制。");
  const raw = atob(data.base64), bytes = Uint8Array.from(raw, (value) => value.charCodeAt(0));
  const url = URL.createObjectURL(new Blob([bytes], { type: data.mimeType }));
  const link = document.createElement("a");
  link.href = url; link.download = data.filename;
  document.body.appendChild(link); link.click(); link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
  return { status: "downloaded", filename: data.filename };
};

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

  saveStardustConfig: (stardust: StardustConfig, expectedStardust?: StardustConfig) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "save_stardust_config",
      stardust,
      ...(expectedStardust === undefined ? {} : { expected_stardust: expectedStardust }),
    }).then(() => undefined),

  upsertProviderConfig: (providerId: string, provider: ProviderConfig, expectedProvider: ProviderConfig | null) =>
    dispatchProtocolPayload<{ success: boolean; providers: Record<string, ProviderConfig> }>(
      "runtime.elaina", "settings_write", {
        action: "upsert_provider_config",
        provider_id: providerId,
        provider,
        expected_provider: expectedProvider,
      },
    ),

  getStardustChatThreads: (purpose?: StardustChatPurpose) =>
    dispatchProtocolPayload<StardustChatThreadSummary[]>("runtime.elaina", "settings_read", {
      scope: "stardust_chat_threads", ...(purpose === undefined ? {} : { purpose }),
    }),

  getStardustChatThread: (threadId: string) =>
    dispatchProtocolPayload<StardustChatThread>("runtime.elaina", "settings_read", {
      scope: "stardust_chat_thread", thread_id: threadId,
    }),

  getStardustChatWorkspaces: () => dispatchProtocolPayload<StardustChatWorkspaceCatalog>("runtime.elaina", "settings_read", { scope: "stardust_chat_workspaces" }),
  saveStardustChatWorkspaces: (catalog: StardustChatWorkspaceCatalog, expectedRevision: number) => dispatchProtocolPayload<StardustChatWorkspaceCatalog>("runtime.elaina", "settings_write", { action: "stardust_chat_workspaces_save", catalog, expected_revision: expectedRevision }),
  getStardustDrawingWorkspaces: () => dispatchProtocolPayload<StardustDrawingWorkspaceCatalog>("runtime.elaina", "settings_read", { scope: "stardust_drawing_workspaces" }),
  saveStardustDrawingWorkspaces: (catalog: StardustDrawingWorkspaceCatalog, expectedRevision: number) => dispatchProtocolPayload<StardustDrawingWorkspaceCatalog>("runtime.elaina", "settings_write", { action: "stardust_drawing_workspaces_save", catalog, expected_revision: expectedRevision }),
  pickStardustOutputDirectory: async (initialDirectory?: string) => {
    const result = await dispatchProtocolPayload<{ status: "selected" | "cancelled" | "unsupported"; path?: string }>("runtime.elaina", "settings_write", { action: "stardust_choose_output_directory", ...(initialDirectory ? { initial_directory: initialDirectory } : {}) });
    if (result.status === "cancelled") return null;
    if (result.status !== "selected" || !result.path) throw new Error("当前环境无法选择文件夹；请手动输入保存目录，或使用浏览器下载位置。");
    return result.path;
  },
  exportStardustChatThread: (threadId: string, format: StardustChatExportFormat, expectedRevision?: number) => dispatchProtocolPayload<StardustSaveResult | { status: "unsupported"; data: StardustExportData }>("runtime.elaina", "settings_write", { action: "stardust_chat_export", thread_id: threadId, format, save_as: true, ...(expectedRevision === undefined ? {} : { expected_revision: expectedRevision }) }).then((result) => completeStardustSave(result, threadId, expectedRevision)),
  exportStardustDrawingImage: (jobId: string, workspaceId?: string, expectedRevision?: number) => dispatchProtocolPayload<StardustSaveResult | { status: "unsupported"; data: StardustExportData }>("runtime.elaina", "settings_write", { action: "stardust_drawing_export_original", job_id: jobId, save_as: true, ...(workspaceId === undefined ? {} : { workspace_id: workspaceId }), ...(expectedRevision === undefined ? {} : { expected_revision: expectedRevision }) }).then((result) => completeStardustSave(result, jobId, expectedRevision)),

  createStardustChatThread: (purpose: StardustChatPurpose, title: string, settings?: StardustChatSettings, workspaceId?: string, workspaceRevision?: number) =>
    dispatchProtocolPayload<StardustChatThread>("runtime.elaina", "settings_write", {
      action: "stardust_chat_create", purpose, title,
      ...(settings === undefined ? {} : { settings }),
      ...(workspaceId === undefined ? {} : { workspace_id: workspaceId }),
      ...(workspaceRevision === undefined ? {} : { workspace_revision: workspaceRevision }),
    }),

  renameStardustChatThread: (threadId: string, title: string) =>
    dispatchProtocolPayload<StardustChatThread>("runtime.elaina", "settings_write", {
      action: "stardust_chat_rename", thread_id: threadId, title,
    }),

  deleteStardustChatThread: (threadId: string) =>
    dispatchProtocolPayload<{ success: boolean; deleted: boolean }>("runtime.elaina", "settings_write", {
      action: "stardust_chat_delete", thread_id: threadId,
    }),

  sendStardustChat: (request: StardustChatSendRequest) =>
    dispatchProtocolPayload<StardustChatAccepted>("runtime.elaina", "settings_write", {
      action: "stardust_chat_send", thread_id: request.threadId,
      input: request.input, models: request.models,
      ...(request.parentResponseId === undefined ? {} : { parent_response_id: request.parentResponseId }),
      ...(request.languages === undefined ? {} : { languages: request.languages }),
      ...(request.attachmentRefs === undefined ? {} : { attachment_refs: request.attachmentRefs }),
      ...(request.noteRefs === undefined ? {} : { note_refs: request.noteRefs }),
      ...(request.knowledgeBaseRefs === undefined ? {} : { knowledge_base_refs: request.knowledgeBaseRefs }),
    }),

  selectStardustChatResponse: (threadId: string, exchangeId: string, responseId: string) =>
    dispatchProtocolPayload<StardustChatThread>("runtime.elaina", "settings_write", {
      action: "stardust_chat_select_response", thread_id: threadId,
      exchange_id: exchangeId, response_id: responseId,
    }),

  cancelStardustChat: (threadId: string, exchangeId: string, responseId?: string) =>
    dispatchProtocolPayload<StardustChatThread>("runtime.elaina", "settings_write", {
      action: "stardust_chat_cancel", thread_id: threadId, exchange_id: exchangeId,
      ...(responseId === undefined ? {} : { response_id: responseId }),
    }),

  getStardustResources: () =>
    dispatchProtocolPayload<StardustResourceSummary[]>("runtime.elaina", "settings_read", { scope: "stardust_resources" }),
  getStardustResource: (resourceId: string) =>
    dispatchProtocolPayload<StardustResourceRecord>("runtime.elaina", "settings_read", { scope: "stardust_resource", resource_id: resourceId }),
  getStardustResourceContent: (resourceId: string, revision?: number, includeOriginal = false) =>
    dispatchProtocolPayload<StardustResourceContent>("runtime.elaina", "settings_read", {
      scope: "stardust_resource_content", resource_id: resourceId,
      ...(revision === undefined ? {} : { revision }), ...(includeOriginal ? { include_original: true } : {}),
    }),
  importStardustResource: (displayName: string, fileBase64: string, mimeType?: string) =>
    dispatchProtocolPayload<StardustResourceRecord>("runtime.elaina", "settings_write", {
      action: "stardust_resource_import", display_name: displayName, file_base64: fileBase64,
      ...(mimeType === undefined ? {} : { mime_type: mimeType }),
    }),
  createStardustNote: (title: string, text: string) =>
    dispatchProtocolPayload<StardustResourceRecord>("runtime.elaina", "settings_write", { action: "stardust_resource_note_create", title, text }),
  saveStardustNote: (resourceId: string, expectedRevision: number, title: string, text: string) =>
    dispatchProtocolPayload<StardustResourceRecord>("runtime.elaina", "settings_write", {
      action: "stardust_resource_note_save", resource_id: resourceId, expected_revision: expectedRevision, title, text,
    }),
  deleteStardustResource: (resourceId: string, expectedRevision: number) =>
    dispatchProtocolPayload<StardustResourceRecord>("runtime.elaina", "settings_write", {
      action: "stardust_resource_delete", resource_id: resourceId, expected_revision: expectedRevision,
    }),
  getStardustKnowledgeBases: () =>
    dispatchProtocolPayload<StardustKnowledgeSummary[]>("runtime.elaina", "settings_read", { scope: "stardust_knowledgebases" }),
  getStardustKnowledgeBase: (knowledgeBaseId: string) =>
    dispatchProtocolPayload<StardustKnowledgeRecord>("runtime.elaina", "settings_read", { scope: "stardust_knowledgebase", knowledge_base_id: knowledgeBaseId }),
  createStardustKnowledgeBase: (name: string, members: StardustResourceRef[]) =>
    dispatchProtocolPayload<StardustKnowledgeRecord>("runtime.elaina", "settings_write", { action: "stardust_knowledge_create", name, members }),
  updateStardustKnowledgeBase: (knowledgeBaseId: string, expectedRevision: number, name: string, members: StardustResourceRef[]) =>
    dispatchProtocolPayload<StardustKnowledgeRecord>("runtime.elaina", "settings_write", {
      action: "stardust_knowledge_update", knowledge_base_id: knowledgeBaseId, expected_revision: expectedRevision, name, members,
    }),
  deleteStardustKnowledgeBase: (knowledgeBaseId: string, expectedRevision: number) =>
    dispatchProtocolPayload<StardustKnowledgeRecord>("runtime.elaina", "settings_write", {
      action: "stardust_knowledge_delete", knowledge_base_id: knowledgeBaseId, expected_revision: expectedRevision,
    }),
  searchStardustKnowledgeBase: (knowledgeBaseId: string, expectedRevision: number, query: string, limit = 6) =>
    dispatchProtocolPayload<StardustKnowledgeSearch>("runtime.elaina", "settings_read", {
      scope: "stardust_knowledge_search", knowledge_base_id: knowledgeBaseId, expected_revision: expectedRevision, query, limit,
    }),

  getStardustDrawingJobs: () => dispatchProtocolPayload<StardustDrawingJob[]>("runtime.elaina", "settings_read", { scope: "stardust_drawing_jobs" }),
  getStardustCodeCatalog: () => dispatchProtocolPayload<StardustCodeCatalogEntry[]>("runtime.elaina", "settings_read", { scope: "stardust_code_catalog" }),
  getStardustCodePlugins: () => dispatchProtocolPayload<StardustCodePlugin[]>("runtime.elaina", "settings_read", { scope: "stardust_code_plugins" }),
  getStardustCodeWorkspaces: () => dispatchProtocolPayload<StardustCodeWorkspace[]>("runtime.elaina", "settings_read", { scope: "stardust_code_workspaces" }),
  getStardustCodeSessions: () => dispatchProtocolPayload<StardustCodeSessionSummary[]>("runtime.elaina", "settings_read", { scope: "stardust_code_sessions" }),
  getStardustCodeSession: (sessionId: string) => dispatchProtocolPayload<StardustCodeSession>("runtime.elaina", "settings_read", { scope: "stardust_code_session", session_id: sessionId }),
  getStardustCodeHistory: (sessionId: string, afterSeq = 0, limit = 64) => dispatchProtocolPayload<StardustCodeHistoryPage>("runtime.elaina", "settings_read", { scope: "stardust_code_history", session_id: sessionId, after_seq: afterSeq, limit }),
  discoverStardustCodeRuntime: (runtime: StardustCodeRuntimeSelection) => dispatchProtocolPayload<StardustCodeRuntimeDiscovery>("runtime.elaina", "settings_write", { action: "stardust_code_runtime_discover", runtime }),
  installStardustCodePlugin: (request: StardustCodeInstallRequest) => dispatchProtocolPayload<StardustCodePlugin>("runtime.elaina", "settings_write", { action: "stardust_code_install", request }),
  registerStardustCodeCustom: (request: StardustCodeCustomRegisterRequest) => dispatchProtocolPayload<StardustCodePlugin>("runtime.elaina", "settings_write", { action: "stardust_code_custom_register", request }),
  saveStardustCodePlugin: (request: StardustCodePluginSaveRequest) => dispatchProtocolPayload<StardustCodePlugin>("runtime.elaina", "settings_write", { action: "stardust_code_plugin_save", request }),
  probeStardustCodePlugin: (pluginId: string, expectedRevision: number) => dispatchProtocolPayload<StardustCodePlugin>("runtime.elaina", "settings_write", { action: "stardust_code_plugin_probe", plugin_id: pluginId, expected_revision: expectedRevision }),
  removeStardustCodePlugin: (pluginId: string, expectedRevision: number) => dispatchProtocolPayload<{ success: boolean; removed: boolean }>("runtime.elaina", "settings_write", { action: "stardust_code_plugin_remove", plugin_id: pluginId, expected_revision: expectedRevision }),
  prepareStardustCodeWorkspace: (request: StardustCodeWorkspaceRequest) => dispatchProtocolPayload<StardustCodeWorkspace>("runtime.elaina", "settings_write", { action: "stardust_code_workspace_prepare", request }),
  startStardustCodeSession: (request: StardustCodeStartRequest) => dispatchProtocolPayload<StardustCodeSession>("runtime.elaina", "settings_write", { action: "stardust_code_start", request }),
  sendStardustCodePrompt: (request: StardustCodeSendRequest) => dispatchProtocolPayload<StardustCodeSession>("runtime.elaina", "settings_write", { action: "stardust_code_send", request }),
  answerStardustCodePermission: (request: StardustCodePermissionAnswer) => dispatchProtocolPayload<StardustCodeSession>("runtime.elaina", "settings_write", { action: "stardust_code_permission_answer", request }),
  cancelStardustCodeTurn: (sessionId: string, turnId: string, expectedRevision: number) => dispatchProtocolPayload<StardustCodeSession>("runtime.elaina", "settings_write", { action: "stardust_code_cancel", session_id: sessionId, turn_id: turnId, expected_revision: expectedRevision }),
  closeStardustCodeSession: (sessionId: string, expectedRevision: number) => dispatchProtocolPayload<StardustCodeSession>("runtime.elaina", "settings_write", { action: "stardust_code_close", session_id: sessionId, expected_revision: expectedRevision }),
  resumeStardustCodeSession: (sessionId: string, expectedRevision: number) => dispatchProtocolPayload<StardustCodeSession>("runtime.elaina", "settings_write", { action: "stardust_code_resume", session_id: sessionId, expected_revision: expectedRevision }),
  deleteStardustCodeSession: (sessionId: string, expectedRevision: number) => dispatchProtocolPayload<{ success: boolean; removed: boolean }>("runtime.elaina", "settings_write", { action: "stardust_code_session_delete", session_id: sessionId, expected_revision: expectedRevision }),

  getStardustAgentAssistants: () => dispatchProtocolPayload<StardustAgentAssistant[]>("runtime.elaina", "settings_read", { scope: "stardust_agent_assistants" }),
  getStardustAgentAssistant: (assistantId: string) => dispatchProtocolPayload<StardustAgentAssistant>("runtime.elaina", "settings_read", { scope: "stardust_agent_assistant", assistant_id: assistantId }),
  getStardustAgentTools: () => dispatchProtocolPayload<StardustAgentToolInfo[]>("runtime.elaina", "settings_read", { scope: "stardust_agent_tools" }),
  getStardustAgentTasks: () => dispatchProtocolPayload<StardustAgentTask[]>("runtime.elaina", "settings_read", { scope: "stardust_agent_tasks" }),
  getStardustAgentTask: (taskId: string) => dispatchProtocolPayload<StardustAgentTask>("runtime.elaina", "settings_read", { scope: "stardust_agent_task", task_id: taskId }),
  createStardustAgentAssistant: (assistant: StardustAgentAssistantDraft) => dispatchProtocolPayload<StardustAgentAssistant>("runtime.elaina", "settings_write", { action: "stardust_agent_assistant_create", assistant }),
  saveStardustAgentAssistant: (assistantId: string, expectedRevision: number, assistant: StardustAgentAssistantDraft) => dispatchProtocolPayload<StardustAgentAssistant>("runtime.elaina", "settings_write", { action: "stardust_agent_assistant_save", assistant_id: assistantId, expected_revision: expectedRevision, assistant }),
  deleteStardustAgentAssistant: (assistantId: string, expectedRevision: number) => dispatchProtocolPayload<{ success: boolean; deleted: boolean }>("runtime.elaina", "settings_write", { action: "stardust_agent_assistant_delete", assistant_id: assistantId, expected_revision: expectedRevision }),
  startStardustAgent: (request: StardustAgentStartRequest) => dispatchProtocolPayload<StardustAgentTask>("runtime.elaina", "settings_write", { action: "stardust_agent_start", assistant_id: request.assistantId, expected_revision: request.expectedRevision, prompt: request.prompt, route: request.route, tools: request.tools, ...(request.parentId ? { parent_id: request.parentId } : {}) }),
  cancelStardustAgent: (taskId: string) => dispatchProtocolPayload<StardustAgentTask>("runtime.elaina", "settings_write", { action: "stardust_agent_cancel", task_id: taskId }),
  deleteStardustAgentTask: (taskId: string) => dispatchProtocolPayload<{ success: boolean; deleted: boolean }>("runtime.elaina", "settings_write", { action: "stardust_agent_delete", task_id: taskId }),
  getStardustDrawingJob: (jobId: string) => dispatchProtocolPayload<StardustDrawingJob>("runtime.elaina", "settings_read", { scope: "stardust_drawing_job", job_id: jobId }),
  getStardustDrawingImage: (jobId: string) => dispatchProtocolPayload<StardustDrawingImage>("runtime.elaina", "settings_read", { scope: "stardust_drawing_image", job_id: jobId }),
  startStardustDrawing: (request: StardustDrawingRequest) => dispatchProtocolPayload<StardustDrawingJob>("runtime.elaina", "settings_write", {
    action: "stardust_drawing_start", prompt: request.prompt, route: request.route, options: request.options,
    ...(request.workspaceId === undefined ? {} : { workspace_id: request.workspaceId }),
    ...(request.workspaceRevision === undefined ? {} : { workspace_revision: request.workspaceRevision }),
  }),
  cancelStardustDrawing: (jobId: string) => dispatchProtocolPayload<StardustDrawingJob>("runtime.elaina", "settings_write", { action: "stardust_drawing_cancel", job_id: jobId }),
  deleteStardustDrawing: (jobId: string) => dispatchProtocolPayload<{ success: boolean; deleted: boolean }>("runtime.elaina", "settings_write", { action: "stardust_drawing_delete", job_id: jobId }),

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

  refreshAllProviderModels: (providers?: Record<string, ProviderConfig>) =>
    dispatchProtocolPayload<ModelCatalogRefreshResult>(
      "runtime.elaina",
      "settings_write",
      { action: "refresh_all_provider_models", providers },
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

  wardrobePreviewSkin: (
    skinPath: string,
    previewToken?: string,
    baselineRevision?: number,
  ) =>
    dispatchProtocolCommand("runtime.elaina", "settings_write", {
      action: "wardrobe_preview_skin",
      skin_path: skinPath,
      ...(previewToken ? { preview_token: previewToken } : {}),
      ...(baselineRevision !== undefined ? { baseline_revision: baselineRevision } : {}),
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

  getWardrobeState: () =>
    dispatchProtocolPayload<{
      committed_skin: string;
      effective_skin: string;
      has_preview_session: boolean;
      revision: number;
      preview_skin?: string;
      preview_token?: string;
      baseline_revision?: number;
    }>("runtime.elaina", "settings_read", { scope: "wardrobe_state" }),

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

  getV3TransitionFramework: () =>
    dispatchProtocolPayload<V3TransitionFramework>(
      "runtime.elaina",
      "settings_read",
      { scope: "v3_transition_framework" },
    ),

  recordMemoryAudit: (summary: string, eventType: string = "memory_audit") =>
    dispatchProtocolPayload<{ success: boolean; event_type: string; summary: string }>(
      "runtime.elaina",
      "settings_write",
      { action: "record_memory_audit", summary, event_type: eventType },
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

  invokePlugin: (request: PluginInvokePayload) =>
    dispatchProtocolPayload<CommandResultEnvelope>("runtime.elaina", "plugin_invoke", {
      target: request.target,
      payload: request.payload ?? {},
    }),

  getAvatarPath: () =>
    dispatchProtocolPayload<string>("capability.renderer_resource", "render_resource_read", {
      resource: "avatar_path",
    }),

  loadMascotLayout: <TLayout>() =>
    dispatchProtocolPayload<TLayout>("capability.renderer_resource", "render_resource_read", {
      resource: "mascot_layout",
    }),

  getGlobalCursorPosition: () =>
    dispatchProtocolPayload<[number, number]>("window.main", "pointer_position_read", {}),

  sendDialogueText: (text: string, options: DialogueTextOptions) =>
    dispatchDialogueText(text, options),

  startDialogueTextTracked: (
    text: string,
    options: DialogueTextOptions,
    onPrepared?: (correlationId: string) => void,
  ) => startDialogueTextDispatch(text, options, onPrepared),

  sendDialogueTextTracked: (text: string, options: DialogueTextOptions) => {
    const handle = startDialogueTextDispatch(text, options);
    return handle.completion.then(() => handle.correlationId);
  },

  sendDialogueAudio: (audio: number[]) =>
    dispatchProtocolCommand("engine.dialogue", "dialogue_send_audio", { audio }, "turn").then(
      () => undefined,
    ),

  interruptDialogue: (request: DialogueInterruptionRequest = { kind: "direct_send" }) =>
    dispatchProtocolPayload<DialogueInterruptionResult>(
      "engine.dialogue",
      "dialogue_interrupt",
      { ...request },
      "turn",
    ),

  interruptConversation: (sessionId: string, request: DialogueInterruptionRequest) =>
    dispatchProtocolPayload<DialogueInterruptionResult>(
      "engine.stardust.conversation",
      "dialogue_interrupt",
      { ...request, session_id: sessionId, owner: "stardust", subsystem: "conversation" },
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

  getConversationSession: (sessionId: string) =>
    dispatchProtocolPayload<ConversationSessionState>("runtime.elaina", "settings_read", {
      scope: "conversation_session",
      session_id: sessionId,
    }),

  importConversationCharacterCard: (sessionId: string, card: unknown) =>
    dispatchProtocolPayload<ConversationSessionState>("runtime.elaina", "settings_write", {
      action: "conversation_import_character_card",
      session_id: sessionId,
      card,
    }),

  importConversationCharacterCardFile: (sessionId: string, fileBase64: string) =>
    dispatchProtocolPayload<ConversationSessionState>("runtime.elaina", "settings_write", {
      action: "conversation_import_character_card",
      session_id: sessionId,
      file_base64: fileBase64,
    }),

  reviewConversationCharacterCard: (
    sessionId: string,
    cardId: string,
    approved: boolean,
    promptInstructionsReviewed?: boolean,
    expectedPrompts?: { systemPrompt: string; postHistoryInstructions: string },
  ) => {
    if (promptInstructionsReviewed === true && (
      typeof expectedPrompts?.systemPrompt !== "string"
      || typeof expectedPrompts?.postHistoryInstructions !== "string"
    )) {
      throw new Error("Card prompt approval requires the previewed prompt snapshot");
    }
    return dispatchProtocolPayload<ConversationSessionState>("runtime.elaina", "settings_write", {
      action: "conversation_review_character_card",
      session_id: sessionId,
      card_id: cardId,
      approved,
      ...(promptInstructionsReviewed === undefined ? {} : {
        prompt_instructions_reviewed: promptInstructionsReviewed,
      }),
      ...(promptInstructionsReviewed === true ? {
        expected_system_prompt: expectedPrompts!.systemPrompt,
        expected_post_history_instructions: expectedPrompts!.postHistoryInstructions,
      } : {}),
    });
  },

  selectConversationAlternative: (sessionId: string, alternativeId: string) =>
    dispatchProtocolPayload<ConversationSessionState>("runtime.elaina", "settings_write", {
      action: "conversation_select_alternative",
      session_id: sessionId,
      alternative_id: alternativeId,
    }),

  createConversationBranch: (sessionId: string, forkTurnId?: string) =>
    dispatchProtocolPayload<ConversationSessionState>("runtime.elaina", "settings_write", {
      action: "conversation_create_branch",
      session_id: sessionId,
      ...(forkTurnId ? { fork_turn_id: forkTurnId } : {}),
    }),

  readCodingAgentSessions: (options: CodingAgentReadSessionsOptions = {}) =>
    dispatchProtocolPayload<CodingAgentSessionList>("runtime.elaina", "settings_read", {
      scope: "coding_agent_sessions",
      ...(options.limit === undefined ? {} : { limit: options.limit }),
      include_archived: options.includeArchived ?? false,
    }),

  readCodingAgentSession: (id: string) =>
    dispatchProtocolPayload<CodingAgentSessionDetail>("runtime.elaina", "settings_read", {
      scope: "coding_agent_session",
      id,
    }),

  readCodingAgentStatus: (sessionId?: string, includeArchived = false) =>
    dispatchProtocolPayload<CodingAgentSessionList | CodingAgentSessionDetail>(
      "capability.coding_agent_read_status",
      "coding_agent_read_status",
      {
        ...(sessionId ? { session_id: sessionId } : {}),
        include_archived: includeArchived,
      },
    ),

  readCodingAgentLogTail: (sessionId: string, maxBytes: number = 12_288) =>
    dispatchProtocolPayload<CodingAgentSessionDetail>(
      "capability.coding_agent_read_log_tail",
      "coding_agent_read_log_tail",
      {
        session_id: sessionId,
        max_bytes: maxBytes,
      },
    ),

  startCodingAgentSession: (payload: CodingAgentStartSessionPayload) =>
    dispatchProtocolCommand("capability.coding_agent_start_session", "coding_agent_start_session", {
      adapter: payload.adapter,
      goal: payload.goal,
      ...(payload.workspaceRoot ? { workspace_root: payload.workspaceRoot } : {}),
      ...(payload.approvalPolicy ? { approval_policy: payload.approvalPolicy } : {}),
      ...(payload.networkRequired === undefined ? {} : { network_required: payload.networkRequired }),
      ...(payload.networkPurpose ? { network_purpose: payload.networkPurpose } : {}),
    }).then(() => undefined),

  sendCodingAgentMessage: (sessionId: string, adapter: CodingAgentAdapter, text: string) =>
    dispatchProtocolPayload<CodingAgentCommandStatus>(
      "capability.coding_agent_send_message",
      "coding_agent_send_message",
      {
        session_id: sessionId,
        adapter,
        text,
      },
    ),

  cancelCodingAgentSession: (sessionId: string, adapter: CodingAgentAdapter) =>
    dispatchProtocolPayload<CodingAgentCommandStatus>(
      "capability.coding_agent_cancel_session",
      "coding_agent_cancel_session",
      {
        session_id: sessionId,
        adapter,
      },
    ),

  collectCodingAgentDiff: (sessionId: string) =>
    dispatchProtocolPayload<CodingAgentDiffSummary>(
      "capability.coding_agent_collect_diff",
      "coding_agent_collect_diff",
      { session_id: sessionId },
    ),

  collectCodingAgentArtifacts: (sessionId: string) =>
    dispatchProtocolPayload<CodingAgentArtifactsResult>(
      "capability.coding_agent_collect_artifacts",
      "coding_agent_collect_artifacts",
      { session_id: sessionId },
    ),

  approveCodingAgentStep: (payload: CodingAgentApproveStepPayload) =>
    dispatchProtocolPayload<CodingAgentCommandStatus>(
      "capability.coding_agent_approve_step",
      "coding_agent_approve_step",
      {
        session_id: payload.sessionId,
        adapter: payload.adapter,
        approval_id: payload.approvalId,
        granted: payload.granted,
        action_kind: payload.actionKind,
        workspace_root: payload.workspaceRoot,
        ...(payload.note ? { note: payload.note } : {}),
        ...(payload.context === undefined ? {} : { context: payload.context }),
      },
    ),

  discardCodingAgentSession: (
    sessionId: string,
    adapter: CodingAgentAdapter,
    workspaceRoot: string,
  ) =>
    dispatchProtocolPayload<CodingAgentCommandStatus>(
      "capability.coding_agent_discard_session",
      "coding_agent_discard_session",
      {
        session_id: sessionId,
        adapter,
        workspace_root: workspaceRoot,
      },
    ),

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

  getLumosTaskQueue: () =>
    dispatchProtocolPayload<LumosTaskQueueSummary>("runtime.elaina", "settings_read", {
      scope: "lumos_task_queue",
    }),

  getLifeState: () =>
    dispatchProtocolPayload<LifeStateSnapshot>("runtime.elaina", "settings_read", {
      scope: "life_state",
    }),

  queryWeather: (lat: number, lon: number) =>
    dispatchProtocolPayload<WeatherConditions>("runtime.elaina", "settings_write", {
      action: "query_weather",
      latitude: lat,
      longitude: lon,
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

  getV3ReleaseGate: () =>
    dispatchProtocolPayload<V3ReleaseGateSnapshot>("runtime.elaina", "settings_read", {
      scope: "v3_release_gate",
    }),

  writeV3ReleaseEvidence: () =>
    dispatchProtocolPayload<V3ReleaseEvidenceWriteResult>("runtime.elaina", "settings_write", {
      action: "write_v3_release_evidence",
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

  updateTask: (payload: UpdateTaskPayload) =>
    dispatchProtocolPayload<TaskRecord>("runtime.elaina", "settings_write", {
      action: "update_task",
      ...payload,
    } as Record<string, unknown>),

  cancelTask: (id: string) =>
    dispatchProtocolPayload<TaskRecord>("runtime.elaina", "settings_write", {
      action: "cancel_task",
      id,
    }),

  createActionPlan: (taskId: string, steps?: ActionStep[]) =>
    dispatchProtocolPayload<ActionPlan>("runtime.elaina", "settings_write", {
      action: "create_action_plan",
      task_id: taskId,
      ...(steps ? { steps } : {}),
    }),

  startActionPlan: (id: string) =>
    dispatchProtocolPayload<ActionPlan>("runtime.elaina", "settings_write", {
      action: "start_action_plan",
      id,
    }),

  executeActionPlan: (id: string) =>
    dispatchProtocolPayload<ActionPlan>("runtime.elaina", "settings_write", {
      action: "execute_action_plan",
      id,
    }),

  completeActionStep: (planId: string, stepId: string, result?: unknown) =>
    dispatchProtocolPayload<ActionPlan>("runtime.elaina", "settings_write", {
      action: "complete_action_step",
      plan_id: planId,
      step_id: stepId,
      result: result ?? null,
    }),

  failActionStep: (planId: string, stepId: string, error: string) =>
    dispatchProtocolPayload<ActionPlan>("runtime.elaina", "settings_write", {
      action: "fail_action_step",
      plan_id: planId,
      step_id: stepId,
      error,
    }),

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

  sendCustomAgentMessage: (request: CustomAgentRequest) => {
    const hasConversation = request.conversation_id !== undefined;
    const hasParticipant = request.participant_id !== undefined;
    if (hasConversation !== hasParticipant) {
      throw new Error("Custom agent room scope requires both conversation_id and participant_id");
    }
    if (!hasConversation) {
      return dispatchProtocolPayload<string>("engine.dialogue", "dialogue_custom_agent", {
        ...request,
      });
    }
    const sessionId = request.conversation_id;
    const participantId = request.participant_id;
    if (
      typeof sessionId !== "string"
      || !/^[A-Za-z0-9._:-]{1,128}$/.test(sessionId)
      || typeof participantId !== "string"
      || !/^[A-Za-z0-9._:-]{1,128}$/.test(participantId)
    ) {
      throw new Error("Custom agent room scope requires canonical conversation_id and participant_id");
    }
    return dispatchProtocolPayload<string>("engine.stardust.conversation", "dialogue_custom_agent", {
      ...request,
      session_id: sessionId,
      owner: "stardust",
      subsystem: "conversation",
      turn_context: { origin: "direct", conversation: { sessionId } },
    }, "turn");
  },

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

  prepareCachedSpeech: (text: string, mood: string, language: string) =>
    dispatchProtocolPayload<{ wav_path: string }>(
      "service.tts", "speech_synthesize", { text, mood, language }),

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

  getSocialAccountStatus: (connectorId: string) =>
    dispatchProtocolPayload<unknown>("runtime.elaina", "settings_read", {
      scope: "social_account",
      connector_id: connectorId,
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
};
