/**
 * Pure TypeScript domain contracts & IPC DTO types for Elaina Theater.
 * Re-exported via `Service/theaterApi.ts` for backwards-compatible imports.
 */

import type { TheaterIndexTts25Metadata } from "./theaterDomainHelpers";
export type TheaterMemoryScope = "isolated" | "companion_shared";
export type TheaterCameraCue = "center" | "focus_speaker" | "close_up" | "wide" | "shake";
export type TheaterWeatherKind = "rain" | "snow" | "embers" | "sakura" | "dust" | "none";

export interface TheaterVoiceBinding {
  provider?: string | null;
  model: string;
  language: string;
  speaker?: string | null;
  style?: string | null;
  refAudioPath?: string | null;
}

export interface TheaterStageBeat {
  schemaId: string;
  sequence: number;
  surface: "theater" | "companion";
  speakerId: string;
  displayText: string;
  speechText: string;
  speechLanguage: string;
  emotion: string;
  motion: string;
  posture?: string | null;
  pauseAfterMs: number;
  camera?: TheaterCameraCue | null;
  sceneDirective?: {
    sceneTag: string;
    lighting?: string | null;
    bgmMood?: string | null;
    promptHint?: string | null;
    generateCg?: boolean;
  } | null;
  finalBeat: boolean;
}

export type TheaterPromptRole = "system" | "user" | "assistant";
export type TheaterLorebookPosition =
  | "before_char"
  | "after_char"
  | "an_top"
  | "an_bottom"
  | "at_depth"
  | "em_top"
  | "em_bottom"
  | "outlet";
export type TheaterInjectionPosition = "relative" | "in_chat";
export type TheaterOutputProtocolMode = "direct_narrative" | "director_ndjson";
export type TheaterRoleMergeStrategy =
  | "native"
  | "merge_consecutive"
  | "strict_alternating"
  | "single_user";
export type TheaterPrefillMode = "disabled" | "assistant_message" | "fallback_user_hint";
export type TheaterRegexPlacement =
  | "user_input"
  | "ai_output"
  | "slash_command"
  | "prompt_only"
  | "world_info"
  | "reasoning";
export type TheaterRenderMode = "auto" | "grimoire" | "tavern_compat";
export type TheaterResolvedRenderPipeline = "grimoire" | "tavern_compat";

export interface TheaterLorebookEntry {
  id: string;
  name?: string;
  keys: string[];
  secondaryKeys?: string[];
  content: string;
  priority?: number;
  order?: number;
  position?: TheaterLorebookPosition;
  depth?: number;
  role?: TheaterPromptRole;
  enabled?: boolean;
  constant?: boolean;
  selective?: boolean;
  useRegex?: boolean;
  recursive?: boolean;
  preventRecursion?: boolean;
  caseSensitive?: boolean;
  matchWholeWords?: boolean;
  scanDepth?: number | null;
  selectiveLogic?: "and_any" | "not_all" | "not_any" | "and_all";
  excludeRecursion?: boolean;
  sticky?: number | null;
  cooldown?: number | null;
  delay?: number | null;
  useProbability?: boolean;
  probability?: number;
  group?: string;
  groupWeight?: number;
  outletName?: string | null;
  delayUntilRecursion?: number | null;
}

export interface TheaterRegexScript {
  id: string;
  name: string;
  enabled: boolean;
  findRegex: string;
  replaceString: string;
  placement: TheaterRegexPlacement[];
  markdownOnly: boolean;
  promptOnly: boolean;
  runOnEdit: boolean;
  minDepth?: number | null;
  maxDepth?: number | null;
  trimStrings?: string[];
  substituteRegex?: number;
}

export interface TheaterSamplingParams {
  temperature?: number | null;
  topP?: number | null;
  topK?: number | null;
  frequencyPenalty?: number | null;
  presencePenalty?: number | null;
  repetitionPenalty?: number | null;
  minP?: number | null;
  maxTokens?: number | null;
  contextBudgetChars: number;
  contextBudgetTokens?: number | null;
  stop: string[];
  thinkingMode?: string | null;
  reasoningEffort?: string | null;
  includeStreamUsage?: boolean | null;
}

export interface TheaterPromptBlock {
  id: string;
  name: string;
  identifier: string;
  role: TheaterPromptRole;
  content: string;
  enabled: boolean;
  marker: boolean;
  injectionPosition: TheaterInjectionPosition;
  injectionDepth: number;
  injectionOrder: number;
  forbidOverrides?: boolean;
}

export interface TheaterSPresetScriptHook {
  enabled: boolean;
  script: string;
}

export interface TheaterSPresetToolBinding {
  enabled: boolean;
  name: string;
  description: string;
  parameters?: unknown;
  code: string;
  stealth: boolean;
}

export interface TheaterSPresetOutputPreprocessing {
  enabled: boolean;
  script: string;
  consumeToolCalls: boolean;
  toolCallFormatter: TheaterSPresetScriptHook;
}

export interface TheaterSPresetChatSquash {
  enabled: boolean;
  role: string;
  userPrefix: string;
  userSuffix: string;
  charPrefix: string;
  charSuffix: string;
  enableStopString: boolean;
  stopString: string;
  enableSquashedSeparator: boolean;
  squashedSeparatorString: string;
}

export interface TheaterSPresetConfig {
  chatSquash: TheaterSPresetChatSquash;
  toolBindings: Record<string, TheaterSPresetToolBinding>;
  finalRequestProcessing: TheaterSPresetScriptHook;
  outputPreprocessing: TheaterSPresetOutputPreprocessing;
  forcedPostProcessing: { enabled: boolean; mode: string };
}

export interface TheaterTavernHelperButton {
  name: string;
  visible: boolean;
}

export interface TheaterTavernHelperScript {
  id: string;
  name: string;
  content: string;
  info?: string;
  enabled: boolean;
  buttons?: TheaterTavernHelperButton[];
  dataJson?: string | null;
}

export interface TheaterPresetPromptCapabilities {
  injectStageProtocol: boolean;
  wrapMarkerHeaders: boolean;
  preferRawHistory: boolean;
  sinkDynamicLoreToTail: boolean;
}

export interface TheaterPreset {
  id: string;
  name: string;
  version?: string;
  sourceUpdateUrl?: string | null;
  description: string;
  scopeTag?: string;
  tags?: string[];
  builtin: boolean;
  capabilities?: TheaterPresetPromptCapabilities | null;
  outputMode: TheaterOutputProtocolMode;
  roleMerge: TheaterRoleMergeStrategy;
  prefillMode: TheaterPrefillMode;
  assistantPrefill: string;
  sampling: TheaterSamplingParams;
  lorebookMaxEntries: number;
  lorebookMaxChars: number;
  lorebookSemanticThreshold: number;
  lorebookRecursiveDepth: number;
  lorebookScanDepth?: number;
  prompts: TheaterPromptBlock[];
  regexScripts: TheaterRegexScript[];
  tavernHelperScripts?: TheaterTavernHelperScript[];
  spreset?: TheaterSPresetConfig | null;
  spresetEnabled?: boolean;
  /** True when returned from `theater_state { slim: true }` without heavy prompts/regex/scripts/spreset blobs. */
  slim?: boolean;
  promptCount?: number;
  regexCount?: number;
  helperScriptCount?: number;
  hasSpreset?: boolean;
  updatedAt: string;
}

export interface TheaterWorldbook {
  id: string;
  name: string;
  description: string;
  scopeTag?: string;
  tags?: string[];
  enabledGlobally: boolean;
  useSemantic: boolean;
  scanDepth: number;
  maxEntries: number;
  maxChars: number;
  entries: TheaterLorebookEntry[];
  /** True when returned from `theater_state { slim: true }` without heavy entry blobs. */
  slim?: boolean;
  entryCount?: number;
  updatedAt: string;
}

export interface TheaterLorebookHitTrace {
  worldbookName: string;
  entryId: string;
  entryName: string;
  position: TheaterLorebookPosition;
  depth: number;
  outletName?: string | null;
  reason: string;
  score: number;
  chars: number;
}

export interface TheaterPromptTraceMessage {
  role: string;
  source: string;
  content: string;
}

export type PromptTraceMessage = TheaterPromptTraceMessage;

export interface PromptDispatchedMeta {
  provider: string;
  model: string;
  stream: boolean;
  toolsCount: number;
  toolChoice?: string;
  reasoningEffort?: string;
  fallbackRetried: boolean;
}

export type PromptPrefixDiffComparisonKind =
  | "append"
  | "continue"
  | "regenerate"
  | "branch_switch"
  | "initial";

export interface PromptPrefixDiff {
  comparisonKind: PromptPrefixDiffComparisonKind;
  prevMessageCount: number;
  currMessageCount: number;
  stablePrefixMessages: number;
  stablePrefixChars: number;
  prevTotalChars: number;
  prefixReuseRatio: number;
  firstDiffIndex?: number;
  firstDiffRole?: string;
  firstDiffSource?: string;
  prevSnippet?: string;
  currSnippet?: string;
}

export type TheaterPlayMode = "original" | "immersive" | "deep_sim";
export type TheaterBudgetTier = "light" | "standard" | "deep";

export interface TheaterRuntimeStatusSummary {
  playMode: TheaterPlayMode;
  budgetTier: TheaterBudgetTier;
  worldEnabled: boolean;
  worldLawsCount: number;
  worldLoreIncluded: number;
  worldLoreEligible: number;
  worldTriggeredCount: number;
  worldCueTokens: number;
  consciousnessEnabled: boolean;
  consciousnessTemplate?: string | null;
  consciousnessCycle: number;
  consciousnessManualOnly: boolean;
  consciousnessLastFloor?: number | null;
  consciousnessPendingTurns: number;
  consciousnessUncoveredTurns: number;
  contextUsedTokens: number;
  contextBudgetTokens: number;
  outputReserveTokens: number;
  extraModelCalls: number;
}

export interface WorldLawsDistillationPreview {
  eligibleEntryCount: number;
  includedEntryCount: number;
  fullEntryCount?: number;
  truncatedEntryCount: number;
  estimatedInputTokens: number;
  budgetTokens: number;
  outputMaxTokens: number;
  targetLawsMin: number;
  targetLawsMax: number;
  coveragePct: number;
  fullCoveragePct?: number;
}

export type WorldAudienceScope = "public" | "restricted";

export interface TheaterWorldLawItem {
  id: string;
  title: string;
  premise: string;
  consequencePattern: string;
  triggerKeywords: string[];
  audience: WorldAudienceScope;
  sourceIds: string[];
  enabled: boolean;
  userEdited: boolean;
}

export interface TheaterCardWorldLawsCache {
  schemaVersion: number;
  cardId: string;
  sourceFingerprint: string;
  generatedAt: number;
  modelUsed?: string | null;
  laws: TheaterWorldLawItem[];
  eligibleEntryCount?: number;
  includedEntryCount?: number;
  estimatedInputTokens?: number;
}

export interface TheaterCardWorldLawsResponse {
  cardId: string;
  cache: TheaterCardWorldLawsCache | null;
  currentFingerprint: string;
  isStale: boolean;
  preview?: WorldLawsDistillationPreview;
  budgetTier?: TheaterBudgetTier;
}

export interface TheaterDistillCardWorldLawsResponse {
  cardId: string;
  cache: TheaterCardWorldLawsCache;
  cached: boolean;
  generatedCount: number;
  preview?: WorldLawsDistillationPreview;
  budgetTier?: TheaterBudgetTier;
}

export interface TheaterSaveCardWorldLawsResponse {
  cardId: string;
  cache: TheaterCardWorldLawsCache;
}

export type TheaterLedgerQuantityState =
  | { kind: "unknown" }
  | { kind: "known"; amount: number; scale?: number };

export type TheaterLedgerOwner =
  | { kind: "theater_managed" }
  | { kind: "card_mvu"; path: string };

export type TheaterLedgerObligationKind =
  | "debt"
  | "delivery"
  | "supply_contract"
  | "lease"
  | "custom";

export type TheaterLedgerObligationStatus =
  | "open"
  | "partially_settled"
  | "fulfilled"
  | "waived"
  | "disputed"
  | "cancelled";

export interface TheaterLedgerResourceAccount {
  id: string;
  label: string;
  unit: string;
  scale: number;
  owner: TheaterLedgerOwner;
  balance: TheaterLedgerQuantityState;
  shortageThreshold?: number | null;
  updatedAtNodeId?: string | null;
}

export interface TheaterLedgerObligation {
  id: string;
  title: string;
  kind: TheaterLedgerObligationKind;
  creditor: string;
  debtor: string;
  unit: string;
  scale: number;
  remaining: TheaterLedgerQuantityState;
  settledTotal: number;
  dueHint?: string | null;
  status: TheaterLedgerObligationStatus;
  extinguishesRuleIds: string[];
  extinguishesAgendaTags: string[];
  evidenceNote: string;
  createdAtNodeId?: string | null;
  updatedAtNodeId?: string | null;
}

export type TheaterLedgerOp =
  | {
      op: "upsert_resource";
      id: string;
      label: string;
      unit: string;
      scale?: number;
      owner: TheaterLedgerOwner;
      balance: TheaterLedgerQuantityState;
      shortageThreshold?: number | null;
    }
  | {
      op: "adjust_resource";
      resourceId: string;
      delta: number;
    }
  | {
      op: "observe_mvu_balance";
      resourceId: string;
      amount: number;
    }
  | {
      op: "upsert_obligation";
      id: string;
      title: string;
      kind: TheaterLedgerObligationKind;
      creditor: string;
      debtor: string;
      unit: string;
      scale?: number;
      remaining: TheaterLedgerQuantityState;
      dueHint?: string | null;
      extinguishesRuleIds?: string[];
      extinguishesAgendaTags?: string[];
      evidenceNote?: string;
    }
  | {
      op: "record_settlement";
      obligationId: string;
      resourceId?: string | null;
      amount: number;
      markFulfilled?: boolean;
    }
  | {
      op: "extend_due";
      obligationId: string;
      newDueHint: string;
    }
  | {
      op: "transition_obligation";
      obligationId: string;
      nextStatus: TheaterLedgerObligationStatus;
    }
  | {
      op: "reverse_receipt";
      targetReceiptId: string;
    };

export interface TheaterLedgerEntry {
  receiptId: string;
  nodeId: string;
  nodeRevision: number;
  createdAt: number;
  op: TheaterLedgerOp;
  note: string;
}

export interface TheaterResourceLedgerSummary {
  schemaVersion: number;
  resources: TheaterLedgerResourceAccount[];
  openObligations: TheaterLedgerObligation[];
  closedObligations: TheaterLedgerObligation[];
  recentEntries: TheaterLedgerEntry[];
  totalEntryCount: number;
}

export interface TheaterGetResourceLedgerResponse {
  sessionId: string;
  summary: TheaterResourceLedgerSummary;
}

export interface TheaterApplyLedgerOpResponse {
  sessionId: string;
  appliedNew: boolean;
  summary: TheaterResourceLedgerSummary;
  session: TheaterSession;
}

export interface WorldCuratedPremise {
  id: string;
  sourceId: string;
  text: string;
}

export interface WorldCuratedRuleScope {
  audience: WorldAudienceScope;
  place?: string;
  era?: string;
}

export interface WorldCuratedRule {
  id: string;
  cardRevision: string;
  title: string;
  premiseA: WorldCuratedPremise;
  premiseB: WorldCuratedPremise;
  scope: WorldCuratedRuleScope;
  triggers: string[];
  weakestConsequence: string;
  invalidatingEvidence: string[];
  enabled: boolean;
  approvedByDirector: boolean;
}

export type WorldInferenceReasonCode =
  | "disabled"
  | "no_data"
  | "unsupported_clock"
  | "not_relevant"
  | "resolved"
  | "not_visible"
  | "duplicate"
  | "over_budget"
  | "unsafe_position"
  | "conflict"
  | "adopted";

export interface WorldInferenceDiagnostic {
  enabled: boolean;
  adopted: boolean;
  reasonCode: WorldInferenceReasonCode;
  reasonDetail?: string;
  clockStatus?: "missing" | "vague_only" | "structured" | string;
  kind?: string;
  premises: string[];
  depth?: number;
  cueChars?: number;
  cueEstimatedTokens?: number;
  cuePreview?: string;
  inspectedRecords: number;
  checkedPairs: number;
  curatedRulesChecked?: number;
  extractedLoreFacts?: number;
  filteredPrivateCount?: number;
  retainedCandidates: number;
  elapsedMicros: number;
  extraModelRequests: number;
}

export type TheaterEpisodicEventKind =
  | "invitation"
  | "promise"
  | "commission"
  | "debt_or_contract"
  | "confrontation"
  | "directive";

export interface TheaterEpisodicEventTraceItem {
  id: string;
  kind: TheaterEpisodicEventKind;
  status: "pending" | "in_progress" | "resolved";
  title: string;
  initiator?: string;
  targets: string[];
  companions: string[];
  location?: string;
  scheduledTime?: string;
  latestUpdate?: string;
  evidenceFloors: number[];
  witnesses: string[];
}

export interface TheaterBlockedPerspectiveDossierItem {
  taskId: string;
  subjectActor: string;
  reason: string;
  sourceFloor?: number;
}

export interface TheaterEpisodicContinuityTrace {
  injected: boolean;
  estimatedTokens: number;
  maxTokens: number;
  activeEventCount: number;
  resolvedEventCount: number;
  pinnedConstraintCount?: number;
  activeDirectiveCount?: number;
  events: TheaterEpisodicEventTraceItem[];
  staleDossierCount: number;
  maxDossierLagFloors: number;
  blockedPerspectiveDossiers: TheaterBlockedPerspectiveDossierItem[];
}

export interface TheaterMemoryAuditTrace {
  totalBranchFloors: number;
  retainedRawFloors: number[];
  evictedRawFloors: number[];
  compressedFloors: number[];
  chronicleCoveredFloors: number[];
  ragRecalledFloors: number[];
  ragInjectedChars: number;
  episodicSourceFloors: number[];
  activeDossierCount: number;
  historyBudgetTokens: number;
  historyUsedTokens: number;
}

export interface TheaterPromptAssemblyTrace {
  presetId: string;
  presetName: string;
  outputMode: TheaterOutputProtocolMode;
  totalChars: number;
  estimatedTokens?: number;
  contextBudgetTokens?: number;
  outputReserveTokens?: number;
  historyTurnsIncluded: number;
  lorebookHits: TheaterLorebookHitTrace[];
  appliedRegexNames: string[];
  warnings: string[];
  messages: TheaterPromptTraceMessage[];
  spresetMessages?: PromptTraceMessage[];
  dispatchedMessages?: PromptTraceMessage[];
  dispatchedMeta?: PromptDispatchedMeta;
  prefixDiff?: PromptPrefixDiff;
  worldInferenceTrace?: WorldInferenceDiagnostic;
  runtimeStatus?: TheaterRuntimeStatusSummary;
  episodicContinuity?: TheaterEpisodicContinuityTrace;
  episodicContinuityTrace?: TheaterEpisodicContinuityTrace;
  memoryAudit?: TheaterMemoryAuditTrace;
}

export type PromptAssemblyTrace = TheaterPromptAssemblyTrace;

export interface TheaterCharacterCard {
  id: string;
  name: string;
  characterVersion?: string;
  sourceUpdateUrl?: string | null;
  description: string;
  personality: string;
  scenario: string;
  firstMes: string;
  mesExample?: string;
  systemPrompt?: string;
  creatorNotes?: string;
  postHistoryInstructions?: string;
  alternateGreetings?: string[];
  tags: string[];
  visualKind: "layered_rig" | "portrait_sprites" | "card_avatar";
  avatarPath?: string | null;
  expressionSprites?: Record<string, string>;
  voiceBinding?: TheaterVoiceBinding | null;
  memoryScope: TheaterMemoryScope;
  lorebook: TheaterLorebookEntry[];
  linkedWorldbooks?: string[];
  regexScripts?: TheaterRegexScript[];
  tavernHelperScripts?: TheaterTavernHelperScript[];
  /** True when returned from `theater_state { slim: true }` without heavy lorebook/regex/script blobs. */
  isSummary?: boolean;
  lorebookCount?: number;
  regexCount?: number;
  tavernHelperScriptCount?: number;
  alternateGreetingCount?: number;
  hasTavernFrontend?: boolean;
  summaryPreview?: string;
  hasRubyAnalyzer?: boolean;
  rubyAnalyzerConfig?: TheaterPersonaAnalyzerConfig | null;
  consciousnessEnabledPref?: boolean | null;
  consciousnessConfigPref?: TheaterPersonaAnalyzerConfig | null;
}

export interface TheaterTurnMetrics {
  provider: string;
  model: string;
  promptTokens: number;
  completionTokens: number;
  cachedTokens?: number | null;
  totalTokens: number;
  cacheHitRatio?: number | null;
  ttftMs: number;
  firstProseMs?: number;
  promptAssembleMs?: number;
  scriptMs?: number;
  totalMs: number;
  tps: number;
  estimatedCostUsd?: number | null;
  usageEstimated: boolean;
}

export interface TheaterTurn {
  id: string;
  role: "user" | "stage";
  userInput?: string | null;
  userAttachments?: string[];
  beats: TheaterStageBeat[];
  suggestedActions: string[];
  backgroundPath?: string | null;
  cgPath?: string | null;
  cgPrompt?: string | null;
  inlineIllustrations?: TheaterInlineIllustration[];
  thinkingText?: string | null;
  metrics?: TheaterTurnMetrics | null;
  statData?: Record<string, unknown> | null;
  rawOutput?: string | null;
  extra?: Record<string, unknown>;
  createdAt: string;
}

export interface TheaterUserPersona {
  id: string;
  name: string;
  description: string;
  avatarPath?: string | null;
  updatedAt: string;
}

export interface TheaterSessionSummary {
  id: string;
  title: string;
  cardId: string;
  greetingIndex?: number | null;
  openingPreview?: string | null;
  memoryScope: TheaterMemoryScope;
  flowbackOptIn: boolean;
  presetId?: string | null;
  personaId?: string | null;
  userNameOverride?: string | null;
  providerOverride?: string | null;
  modelOverride?: string | null;
  worldbookIds?: string[];
  turnCount: number;
  currentSceneTag?: string | null;
  currentBackgroundPath?: string | null;
  guestCardIds?: string[];
  speakerVoiceMap?: Record<string, string>;
  updatedAt: string;
}

export interface TheaterStoryNode {
  id: string;
  parentId?: string | null;
  userInput?: string | null;
  userAttachments?: string[];
  stageTurn: TheaterTurn;
  statData?: Record<string, unknown> | null;
  extra?: Record<string, unknown>;
  createdAt: string;
}

export interface TheaterMemoryTable {
  id: string;
  name: string;
  columns: string[];
  rows: string[][];
  note: string;
}

export type TheaterMemoryTableUpdateMode = "sidecar" | "inline" | "manual";

export interface TheaterPersonaAnalyzerTask {
  id: string;
  enabled: boolean;
  displayName: string;
  cyclePositions: number[];
  promptKey: string;
  promptTemplate: string;
  outputKey: string;
  extraKeys: string[];
  outputVarName: string;
  outputConstant: boolean;
  position: number;
  depth: number;
  order: number;
  manualOnly: boolean;
  readChatVars: boolean;
  readTagMode: "" | "include" | "exclude" | string;
  readTags: string[];
}

export interface TheaterPersonaFormatProtection {
  beforeTags: string[];
  afterTags: string[];
}

export interface TheaterPersonaAnalyzerConfig {
  enabledByDefault: boolean;
  cycleLength: number;
  useKvSafeDepth: boolean;
  kvSafeDepth: number;
  sanitizeCliches: boolean;
  providerOverride?: string | null;
  modelOverride?: string | null;
  sourceLabel: string;
  templateId?: string | null;
  disciplineNote?: string | null;
  formatProtection: TheaterPersonaFormatProtection;
  tasks: TheaterPersonaAnalyzerTask[];
}

export type TheaterPersonaDossierGroup = "active" | "history" | "pinned";

export type TheaterOntologyPresence = "present" | "offstage" | "latent" | string;

export interface TheaterOntologyMind {
  characterName: string;
  presence: TheaterOntologyPresence;
  coreBeing: string;
  situationalLens: string;
  beingForOthers: string;
  becoming: string;
}

export interface TheaterPersonaDossierEntry {
  id: string;
  taskId: string;
  outputKey: string;
  title: string;
  content: string;
  extraKeys: string[];
  group: TheaterPersonaDossierGroup;
  enabled: boolean;
  constant: boolean;
  depthOverride?: number | null;
  order: number;
  updatedAt: number;
  sourceNodeId?: string | null;
  sanitizedHits: number;
  ontologyMind?: TheaterOntologyMind | null;
}

export interface TheaterPersonaAnalyzerRunResult {
  ok: boolean;
  cancelled?: boolean;
  session: TheaterSession;
  ranCount?: number;
  updatedEntries?: TheaterPersonaDossierEntry[];
}

export interface TheaterPersonaAnalyzerCancelResult {
  ok: boolean;
  cancelled: boolean;
  sessionId?: string;
}

export interface TheaterBranchPersonaState {
  entries: TheaterPersonaDossierEntry[];
  taskBookmarks: Record<string, string>;
  lastRunAt?: number | null;
  lastError?: string | null;
}

export type TheaterMindAxis =
  | "fieldology"
  | "field"
  | "ontology"
  | "epistemology"
  | "teleology";
export type TheaterIdeologyPole = "order" | "conflict" | "center" | "void";
export type TheaterIdeologyMotion = "anchored" | "oscillating" | "sliding" | "rupturing";
export type TheaterIdeologyTargetDomain =
  | "fieldology"
  | "ontology"
  | "epistemology"
  | "teleology"
  | "eros";
export type TheaterMindStabilityKind =
  | "tentative"
  | "habitual"
  | "identity_bound"
  | "author_fixed";
export type TheaterMindAwarenessKind = "avowed" | "implicit_hypothesis" | "recognized";
export type TheaterMindEventStatus =
  | "proposed"
  | "confirmed"
  | "rejected"
  | "withdrawn"
  | "needs_review";
export type TheaterMindAgendaStatus =
  | "intent"
  | "opportunity"
  | "action"
  | "outcome"
  | "deferred"
  | "cancelled";
export type TheaterMindReviewAction =
  | "confirm_event"
  | "reject_event"
  | "withdraw_event"
  | "lock_claim"
  | "unlock_claim"
  | "edit_claim"
  | "resolve_conflict"
  | "lock_ideology_domain"
  | "unlock_ideology_domain"
  | "edit_ideology_domain"
  | "revert_ideology_shift";

export interface TheaterIdeologyTension {
  primary: TheaterIdeologyPole;
  pulling?: TheaterIdeologyPole;
  motion: TheaterIdeologyMotion;
}

export interface TheaterIdeologyDomainState {
  axis: TheaterMindAxis;
  tension: TheaterIdeologyTension;
  foundation: string;
  anchorOrBoundary: string;
  fissureOrTension: string;
  evidenceIds: string[];
  manualLock: boolean;
  lockedBy?: string;
  revision: number;
  updatedAtNodeId?: string;
}

export interface TheaterMindErosAxis {
  tension: TheaterIdeologyTension;
  loveVsLustSplit: string;
  desireVsJouissance: string;
  intimacyTabooAndTrigger: string;
  evidenceIds: string[];
  manualLock: boolean;
  lockedBy?: string;
  revision: number;
  updatedAtNodeId?: string;
}

export interface TheaterMindIdeologyShift {
  id: string;
  targetDomain: string;
  nodeId: string;
  revision: number;
  fromTension: TheaterIdeologyTension;
  toTension: TheaterIdeologyTension;
  failingPremise: string;
  summary: string;
  evidenceIds: string[];
  reverted: boolean;
}

export interface TheaterMindIdeologyState {
  causalLoop: string;
  fieldology?: TheaterIdeologyDomainState;
  ontology?: TheaterIdeologyDomainState;
  epistemology?: TheaterIdeologyDomainState;
  teleology?: TheaterIdeologyDomainState;
  eros?: TheaterMindErosAxis;
  shifts: TheaterMindIdeologyShift[];
}

export interface TheaterMindActorRef {
  actorId: string;
  authorEntityId?: string;
  canonicalName: string;
  aliases: string[];
  source: string;
  firstSeenNodeId?: string;
}

export interface TheaterMindEvidenceRef {
  id: string;
  kind: string;
  sourceId: string;
  sourceRevision: string;
  nodeId?: string;
  scope: string;
  owner: string;
  excerpt: string;
  invalidated: boolean;
}

export interface TheaterMindClaim {
  id: string;
  axis: TheaterMindAxis;
  actorId: string;
  targetId?: string;
  conditions?: string;
  text: string;
  basis: string;
  evidenceIds: string[];
  stability: TheaterMindStabilityKind;
  resistanceFactors: string[];
  unresolvedCounterexamples: string[];
  manualLock: boolean;
  lockedBy?: string;
  revision: number;
  active: boolean;
}

export interface TheaterMindBelief {
  id: string;
  factRef: string;
  actorId: string;
  level: string;
  believedDetail: string;
  openQuestion?: string;
  source: string;
  asOfNodeId: string;
  supersededBy?: string;
}

export interface TheaterMindInterpretation {
  id: string;
  actorId: string;
  hypothesis: string;
  alternatives: string[];
  supportEvidenceIds: string[];
  counterEvidenceIds: string[];
  awareness: TheaterMindAwarenessKind;
  directorOnly: boolean;
}

export interface TheaterMindEvent {
  id: string;
  actorId: string;
  originNodeIds: string[];
  recognizedAtNodeId?: string;
  effectiveFromNodeId?: string;
  beforeClaims: string[];
  afterClaims: string[];
  retainedClaims: string[];
  reinterpretsEvidenceIds: string[];
  failingAssumption: string;
  distinguishingChoice: string;
  status: TheaterMindEventStatus;
  statusReason?: string;
  revision: number;
}

export interface TheaterMindAgenda {
  id: string;
  ownerId: string;
  targetIds: string[];
  intent: string;
  preconditions: string[];
  authority: string;
  timeWindow?: string;
  storyDeadline?: string;
  status: TheaterMindAgendaStatus;
  outcomeRef?: string;
  settledKey?: string;
  disclosedTo: string[];
}

export interface TheaterMindConflictRecord {
  id: string;
  actorId: string;
  baseRevision: number;
  localDeltaId: string;
  remoteDeltaId: string;
  commonConfirmedRevision: number;
  reason: string;
  resolved: boolean;
}

export interface TheaterMindDelta {
  id: string;
  nodeId: string;
  actorId: string;
  baseRevision: number;
  revision: number;
  ops: Array<Record<string, unknown>>;
  requestId: string;
  origin: string;
  sourceFingerprint?: string;
  createdAt: number;
}

export interface TheaterMindActorSummaryItem {
  actorId: string;
  canonicalName: string;
  aliases: string[];
  claimCount: number;
  tensionCount: number;
  pendingEventCount: number;
  confirmedEventCount: number;
  activeAgendaCount: number;
  lockedClaimCount: number;
  hasConflict: boolean;
  revision: number;
  lastUpdatedNodeId?: string;
  ideologyDomainCount?: number;
  hasErosAxis?: boolean;
  ideologyShiftCount?: number;
}

export interface TheaterMindJournalSummary {
  schemaVersion: number;
  enabled: boolean;
  templateId: string;
  journalRevision: number;
  actors: TheaterMindActorSummaryItem[];
  totalConflicts: number;
  lastError?: string;
}

export interface TheaterMindActorView {
  actor: TheaterMindActorRef;
  revision: number;
  ideology?: TheaterMindIdeologyState;
  claims: TheaterMindClaim[];
  beliefs: TheaterMindBelief[];
  interpretations: TheaterMindInterpretation[];
  events: TheaterMindEvent[];
  agendas: TheaterMindAgenda[];
  conflicts: TheaterMindConflictRecord[];
}

export interface TheaterMindHistoryPage {
  sessionId: string;
  leafId: string;
  directorMode: boolean;
  journalRevision: number;
  actors: TheaterMindActorSummaryItem[];
  selectedActorId?: string;
  actorView?: TheaterMindActorView;
  evidence: TheaterMindEvidenceRef[];
  deltas: TheaterMindDelta[];
  nextCursor?: number;
}

export interface TheaterMindReviewResult {
  applied: boolean;
  conflictReason?: string;
  journalRevision: number;
  actorRevision: number;
  summary: TheaterMindJournalSummary;
  actorView?: TheaterMindActorView;
}

export type TheaterUniversalTheme = "auto" | "modern" | "xianxia" | "fantasy";
export type TheaterUniversalResolvedTheme = "modern" | "xianxia" | "fantasy";
export type TheaterUniversalStatusUpdateMode = "sidecar" | "manual";
export type TheaterNarrativePerspectiveMode = "omniscient" | "restricted_present";

export type TheaterCommitmentStatus =
  | "active"
  | "fulfilled"
  | "postponed"
  | "broken"
  | "cancelled";

export type TheaterAwarenessLevel =
  | "known"
  | "partially_informed"
  | "unaware"
  | "misled";

export interface TheaterEpistemicView {
  actor: string;
  level: TheaterAwarenessLevel;
  source?: string;
  knownDetail?: string;
  blindSpot?: string;
  updatedNodeId?: string | null;
}

export interface TheaterUniversalCommitment {
  id: string;
  title: string;
  detail?: string;
  deadline?: string;
  status: TheaterCommitmentStatus;
  statusNote?: string;
  parties?: string[];
  originNodeId?: string | null;
  updatedNodeId?: string | null;
  epistemic?: TheaterEpistemicView[];
}

export interface TheaterUniversalStatusConfig {
  enabled: boolean;
  theme: TheaterUniversalTheme;
  updateMode: TheaterUniversalStatusUpdateMode;
  providerOverride?: string | null;
  modelOverride?: string | null;
  injectD2Projection: boolean;
  customMapImagePath?: string | null;
  perspectiveMode?: TheaterNarrativePerspectiveMode;
}

export interface TheaterUniversalEventRecord {
  id: string;
  timeLabel: string;
  locationName: string;
  summary: string;
  participants: string[];
}

export interface TheaterUniversalSceneState {
  timeLabel: string;
  weatherLabel: string;
  atmosphere: string;
  currentLocationId: string;
  currentLocationName: string;
  recentEvents: TheaterUniversalEventRecord[];
}

export interface TheaterUniversalCharacterState {
  id: string;
  name: string;
  present: boolean;
  locationId: string;
  locationName: string;
  mood: string;
  outfitOuter: string;
  outfitInner: string;
  outfitAccessories: string;
  outfitCondition: string;
  bodyPosture: string;
  bodyCondition: string;
  inventory: string[];
  themeStats: Record<string, string>;
}

export interface TheaterUniversalRelationship {
  id: string;
  sourceName: string;
  targetName: string;
  roleLabel: string;
  addressTerm: string;
  affinity?: number | null;
  trust?: number | null;
  tension?: number | null;
  summary: string;
  promises: string[];
}

export interface TheaterUniversalLocationNode {
  id: string;
  name: string;
  parentId?: string | null;
  kind: string;
  connectedTo: string[];
  persistentDesc: string;
  persistentDetails: string[];
  visited: boolean;
  lastVisitedAt?: number | null;
}

export interface TheaterUniversalWorldState {
  scene: TheaterUniversalSceneState;
  characters: TheaterUniversalCharacterState[];
  relationships: TheaterUniversalRelationship[];
  locations: TheaterUniversalLocationNode[];
  commitments?: TheaterUniversalCommitment[];
  lastUpdatedAt?: number | null;
  lastAnalyzedNodeId?: string | null;
  lastError?: string | null;
}

export interface TheaterChronicleEntry {
  id: string;
  title: string;
  tier: "small" | "grand" | string;
  coveredNodeIds: string[];
  startChapter: number;
  endChapter: number;
  content: string;
  hideCoveredTurns: boolean;
  enabled: boolean;
  createdAt: string;
}

export interface TheaterCompactionSettings {
  pruneOldStatusBlocks: boolean;
  keepRecentStatusTurns: number;
  keepRecentRawChapters: number;
  archiveBatchSize: number;
  summaryProvider?: string | null;
  summaryModel?: string | null;
  autoArchiveEnabled: boolean;
  autoConsolidateThreshold?: number;
  historyRagEnabled?: boolean;
  customSummaryPrompt?: string | null;
}

export type TheaterDrawingPromptTemplate =
  | "natural_prose"
  | "anima3_hybrid"
  | "moss_nl"
  | "danbooru_tags"
  | "custom";

export interface TheaterInlineIllustration {
  id: string;
  anchorText: string;
  title?: string | null;
  prompt: string;
  size?: string | null;
  layoutJson?: string | null;
  imagePath?: string | null;
  status: "planned" | "generating" | "ready" | "error" | string;
  error?: string | null;
}

export interface Chatu8PresetSummary {
  id: string;
  name: string;
  presetKind: string;
  updatedAt: string;
  totalEntries: number;
  enabledEntries: number;
  alwaysEntries: number;
  triggerEntries: number;
}

export interface TheaterDrawingConfig {
  provider?: string | null;
  model?: string | null;
  size?: string | null;
  quality?: string | null;
  stylePrefix: string;
  promptTemplate?: TheaterDrawingPromptTemplate;
  customDistillPrompt?: string;
  negativePrompt?: string;
  comfyWorkflowId?: string | null;
  chatu8PresetId?: string | null;
  chatu8ImageCount?: number | null;
  distillPromptWithLlm: boolean;
  useCardReference: boolean;
  useVisualContinuity?: boolean;
  visualDnaMap?: Record<string, string>;
  distillProvider?: string | null;
  distillModel?: string | null;
  autoBackdrop: boolean;
  autoCg?: boolean;
}

export interface ComfyWorkflowSummary {
  id: string;
  name: string;
  description: string;
  updatedAt: string;
  placeholders: string[];
  nodeCount: number;
}

export interface ComfyAutoMapSummary {
  alreadyTemplated: boolean;
  mappedPositiveNode?: string | null;
  mappedNegativeNode?: string | null;
  mappedLatentNode?: string | null;
  mappedSeedNodes: string[];
  detectedReferenceNodes: string[];
  placeholders: string[];
}

export interface ColabAccountConfig {
  name: string;
  command: string;
  enabled: boolean;
}

export interface ColabComfyConfig {
  accounts: ColabAccountConfig[];
  gpuPriority: string[];
  sessionName: string;
  localPort: number;
  perAttemptTimeoutSecs: number;
  maxRounds: number;
  retryIntervalSecs: number;
  autoGrabContinuously: boolean;
  animaVariant: string;
  driveCacheDir: string;
  hfToken: string;
  idleAutoStopMinutes: number;
  stopVmOnAppExit: boolean;
  customBootstrapScript: string;
}

export interface ColabGrabAttempt {
  round: number;
  account: string;
  gpu: string;
  startedAt: string;
  finishedAt?: string | null;
  outcome: "trying" | "allocated" | "failed" | "timeout" | "cancelled" | string;
  detail: string;
}

export interface ColabRemoteSessionInfo {
  name: string;
  rawLine: string;
  gpu?: string | null;
}

export interface ColabAccountUsage {
  account: string;
  command: string;
  available: boolean;
  usageSummary: string;
  activeSessions: ColabRemoteSessionInfo[];
  error?: string | null;
}

export interface ColabComfyStatusSnapshot {
  phase: "idle" | "grabbing" | "bootstrapping" | "tunneling" | "ready" | "stopping" | "error" | string;
  localUrl: string;
  sshAvailable: boolean;
  hasHfToken?: boolean;
  activeAccount?: string | null;
  activeCommand?: string | null;
  activeSession?: string | null;
  activeGpu?: string | null;
  startedAt?: string | null;
  lastActivityAt?: string | null;
  idleRemainingSecs?: number | null;
  lastError?: string | null;
  comfyProbe?: ComfyProbeResult | null;
  attempts: ColabGrabAttempt[];
  logs: string[];
  accountUsages: ColabAccountUsage[];
}

export interface ComfyProbeResult {
  ok: boolean;
  baseUrl: string;
  comfyVersion?: string | null;
  deviceName?: string | null;
  vramTotalMb?: number | null;
  vramFreeMb?: number | null;
  error?: string | null;
}

export interface TheaterSession {
  id: string;
  title: string;
  cardId: string;
  greetingIndex?: number | null;
  memoryScope: TheaterMemoryScope;
  flowbackOptIn: boolean;
  currentSceneTag?: string | null;
  currentLighting?: string | null;
  currentBgmMood?: string | null;
  currentBackgroundPath?: string | null;
  turns: TheaterTurn[];
  /** True when IPC omitted redundant `turns` because `storyNodes` is authoritative and turns are derived client-side. */
  turnsDerivedFromStoryNodes?: boolean;
  storyNodes?: TheaterStoryNode[];
  activeLeafId?: string | null;
  presetId?: string | null;
  personaId?: string | null;
  userNameOverride?: string | null;
  authorNote?: string;
  authorNoteDepth?: number;
  authorNoteRole?: TheaterPromptRole;
  sceneConstraints?: string[];
  storySummary?: string;
  chronicles?: TheaterChronicleEntry[];
  memoryTables?: TheaterMemoryTable[];
  memoryTableEnabled?: boolean;
  memoryTableAutoExtract?: boolean;
  memoryTableUpdateMode?: TheaterMemoryTableUpdateMode;
  personaAnalyzerEnabled?: boolean;
  personaAnalyzerConfig?: TheaterPersonaAnalyzerConfig | null;
  branchPersonaDossiers?: Record<string, TheaterBranchPersonaState>;
  mindJournalSummary?: TheaterMindJournalSummary;
  worldInferenceEnabled?: boolean;
  playMode?: TheaterPlayMode;
  budgetTier?: TheaterBudgetTier;
  resourceLedgerSummary?: TheaterResourceLedgerSummary | null;
  universalStatusConfig?: TheaterUniversalStatusConfig | null;
  branchUniversalStates?: Record<string, TheaterUniversalWorldState>;
  compaction?: TheaterCompactionSettings;
  streamOutput?: boolean;
  drawing?: TheaterDrawingConfig;
  providerOverride?: string | null;
  modelOverride?: string | null;
  worldbookIds?: string[];
  guestCardIds?: string[];
  speakerVoiceMap?: Record<string, string>;
  variables?: Record<string, string>;
  lastPromptTrace?: TheaterPromptAssemblyTrace | null;
  updatedAt: string;
}

export interface TheaterModelProfile {
  id: string;
  provider: string;
  model: string;
  displayName?: string | null;
  vendorLogo?: string | null;
  temperature?: number | null;
  topP?: number | null;
  topK?: number | null;
  frequencyPenalty?: number | null;
  presencePenalty?: number | null;
  maxTokens?: number | null;
  contextBudgetChars?: number | null;
  contextBudgetTokens?: number | null;
  thinkingMode?: string | null;
  roleMergeStrategy?: TheaterRoleMergeStrategy | null;
  prefillMode?: TheaterPrefillMode | null;
  includeStreamUsage?: boolean | null;
  priceInputPerM?: number | null;
  priceCachedInputPerM?: number | null;
  priceOutputPerM?: number | null;
  priceCurrency?: "USD" | "CNY" | string | null;
  notes: string;
  updatedAt: string;
}

export type TheaterAssetKind = "card" | "worldbook" | "preset" | "bundle";
export type TheaterUpdateSourceKind =
  | "manifest_json"
  | "github_release"
  | "direct_url"
  | "local_path";
export type TheaterPresetMergePolicy = "preserve_user_toggles" | "replace_all";

export interface TheaterAssetSubscription {
  id: string;
  name: string;
  assetKind: TheaterAssetKind;
  targetId: string;
  linkedWorldbookIds: string[];
  linkedPresetId?: string | null;
  sourceKind: TheaterUpdateSourceKind;
  source: string;
  mirrorPrefix?: string | null;
  assetPattern?: string | null;
  installedVersion: string;
  installedSha256: string;
  etag?: string | null;
  lastModified?: string | null;
  presetMergePolicy: TheaterPresetMergePolicy;
  autoCheck: boolean;
  lastCheckedAt?: string | null;
  lastUpdatedAt?: string | null;
  latestVersion?: string | null;
  latestChangelog?: string | null;
  hasUpdate: boolean;
  lastError?: string | null;
}

export interface TheaterDiscoveredUpdateSource {
  assetKind: "card" | "preset";
  targetId: string;
  targetName: string;
  currentVersion: string;
  discoveryKind: "direct" | "reference";
  sourceType: "manifest_json" | "github_release" | "direct_url";
  sourceUrl: string;
  label: string;
  alreadySubscribed: boolean;
}

export interface TheaterBundleUpdatePreviewItem {
  kind: TheaterAssetKind;
  name: string;
  sourceUrl: string;
  sha256?: string | null;
  selected: boolean;
}

export interface TheaterAssetUpdateCheckResult {
  subscriptionId: string;
  name: string;
  assetKind: TheaterAssetKind;
  hasUpdate: boolean;
  currentVersion: string;
  latestVersion: string;
  changelog: string;
  remoteSha256?: string | null;
  etag?: string | null;
  lastModified?: string | null;
  summaryLines: string[];
  bundleItems: TheaterBundleUpdatePreviewItem[];
  error?: string | null;
}

export interface TheaterAssetBackupEntry {
  backupId: string;
  assetKind: TheaterAssetKind;
  targetId: string;
  label: string;
  version: string;
  createdAt: string;
  fileName: string;
  sizeBytes: number;
}

export interface TheaterCardTokenBudget {
  description: number;
  personality: number;
  scenario: number;
  systemPrompt: number;
  postHistoryInstructions: number;
  mesExample: number;
  firstMes: number;
  constantLorebook: number;
  selectiveLorebook: number;
  alwaysOnTotal: number;
  totalWithSelective: number;
}

export interface TheaterCardLintIssue {
  severity: "error" | "warn" | "info";
  section: "basic" | "greetings" | "worldbook" | "regex" | "cover";
  message: string;
  suggestion: string;
}

export interface TheaterCardLintReport {
  tokenBudget: TheaterCardTokenBudget;
  issues: TheaterCardLintIssue[];
  errorCount: number;
  warnCount: number;
}

export interface TheaterCardCopilotProposal {
  id: string;
  op:
    | "set_field"
    | "set_tags"
    | "add_greeting"
    | "update_greeting"
    | "upsert_lorebook"
    | "delete_lorebook"
    | "upsert_regex"
    | string;
  summary: string;
  field?: string;
  value?: string;
  index?: number;
  tags?: string[];
  lorebookEntry?: Partial<TheaterLorebookEntry>;
  regexScript?: Partial<TheaterRegexScript>;
  targetId?: string;
}

export interface TheaterCardCopilotResponse {
  reply: string;
  proposals: TheaterCardCopilotProposal[];
  modelUsed: string;
}

export interface TheaterCardExportResult {
  format: "png" | "json_v3" | "json_v2";
  filename: string;
  mimeType: string;
  base64?: string;
  text?: string;
  bytes?: number;
}

export interface TheaterCardWorkspaceSyncReport {
  directory: string;
  filesWritten: number;
  lorebookFiles: number;
  greetingFiles: number;
}

export interface TheaterGalleryFileEntry {
  fileName: string;
  relativePath: string;
  fullPath: string;
  sizeBytes: number;
}

export interface TheaterCardGalleryScan {
  cardId: string;
  defaultDir: string;
  customDir?: string | null;
  effectiveDir: string;
  exists: boolean;
  files: TheaterGalleryFileEntry[];
}

export interface TheaterGalleryDownloadFailure {
  url: string;
  reason: string;
}

export interface TheaterGalleryDownloadReport {
  cardId: string;
  effectiveDir: string;
  requested: number;
  downloaded: number;
  skipped: number;
  failed: number;
  failures: TheaterGalleryDownloadFailure[];
  scan: TheaterCardGalleryScan;
}

export interface TheaterStateSnapshot {
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  presets?: TheaterPreset[];
  activePresetId?: string | null;
  worldbooks?: TheaterWorldbook[];
  regexScripts?: TheaterRegexScript[];
  modelProfiles?: TheaterModelProfile[];
  personas?: TheaterUserPersona[];
  defaultPersonaId?: string | null;
  globalVars?: Record<string, string>;
  cardVars?: Record<string, Record<string, string>>;
  cardRenderModePrefs?: Record<string, TheaterRenderMode>;
  cardWorldbookPrefs?: Record<string, string[]>;
  cardPresetPrefs?: Record<string, string>;
  cardPersonaPrefs?: Record<
    string,
    string | { personaId?: string | null; userNameOverride?: string | null } | null | undefined
  >;
  cardWorldInferenceRules?: Record<string, WorldCuratedRule[]>;
  cardWorldLaws?: Record<string, TheaterCardWorldLawsCache>;
  cardPlayModePrefs?: Record<string, TheaterPlayMode>;
  cardBudgetTierPrefs?: Record<string, TheaterBudgetTier>;
  injectTypographyGuide?: boolean;
  subscriptions?: TheaterAssetSubscription[];
  activeAudioSurface?: string | null;
}

export interface TheaterPreparedRequestOverride {
  preparedRequest?: Record<string, unknown> | null;
  storageMutations?: Record<string, string | null>;
  chatMetadata?: Record<string, unknown>;
  deferOutputPreprocess?: boolean;
  prepareToken?: string;
  scriptMs?: number;
  spresetMessages?: Array<{ role: string; content: string; source?: string }>;
}

export interface TheaterWorldInfoLoadedEntry {
  uid: number | string;
  id: string;
  world: string;
  book: string;
  comment: string;
  name: string;
  key: string[];
  keys: string[];
  keysecondary: string[];
  content: string;
  constant: boolean;
  selective: boolean;
  order: number;
  position: number | string;
  depth: number;
  role: number | string;
  disable: boolean;
  enabled: boolean;
  [key: string]: unknown;
}

export interface TheaterWorldInfoEntriesLoadedPayload {
  globalLore: TheaterWorldInfoLoadedEntry[];
  characterLore: TheaterWorldInfoLoadedEntry[];
  chatLore: TheaterWorldInfoLoadedEntry[];
  personaLore: TheaterWorldInfoLoadedEntry[];
}

export interface TheaterPreparedTurnResponse {
  prepareToken?: string;
  promptAssembleMs?: number;
  presetId: string;
  presetName: string;
  spresetEnabled: boolean;
  spreset?: TheaterSPresetConfig | null;
  storage: Record<string, string>;
  request: Record<string, unknown>;
  trace: TheaterPromptAssemblyTrace;
  worldInfoLoaded?: TheaterWorldInfoEntriesLoadedPayload;
  context: {
    chatId: string;
    charName: string;
    userName: string;
  };
}

export interface TheaterSendTurnResponse {
  session: TheaterSession;
  latestTurn: TheaterTurn | null;
  sceneStatus?: string | null;
  loreMatched: number;
  promptTrace?: TheaterPromptAssemblyTrace | null;
  streamWarning?: string | null;
  metrics?: TheaterTurnMetrics | null;
  cancelled?: boolean;
  partialSaved?: boolean;
  needsOutputPreprocess?: boolean;
  pendingToken?: string;
  presetId?: string;
  rawText?: string;
  existingProse?: string;
  reasoningRaw?: string;
  toolCalls?: Array<Record<string, unknown>>;
  continued?: boolean;
  memoryWriteTarget: "companion_shared" | "theater_isolated";
}

export interface TheaterSlashBgmDirective {
  command: string;
  action: string;
  url?: string | null;
  mood?: string | null;
  volume?: string | null;
  loopEnabled?: boolean | null;
}

export interface TheaterSlashExecuteResponse {
  pipeOutput: string;
  echoes: string[];
  setInput?: string | null;
  queuedSends: string[];
  d0Injections?: string[];
  bgmDirectives?: TheaterSlashBgmDirective[];
  ephemeralInjections?: Array<{
    id: string;
    content: string;
    position?: string;
    depth?: number;
    role?: string;
    ephemeral?: boolean;
  }>;
  triggerRequested: boolean;
  variablesMutated: boolean;
  messagesMutated: boolean;
  unsupportedCommands: string[];
  session: TheaterSession;
  turnResponse?: TheaterSendTurnResponse | null;
}

export interface TheaterExportJsonlResult {
  filename: string;
  content: string;
  turnCount: number;
}

export interface TheaterExportLightNovelResult {
  format: "markdown" | "html" | string;
  filename: string;
  content: string;
  chapterCount: number;
  imageCount: number;
}

export interface TheaterDraftCgPromptResponse {
  prompt: string;
  usedLlm: boolean;
  warning?: string | null;
  effectiveProvider?: string | null;
  effectiveModel?: string | null;
  effectiveApiType?: string | null;
  hasCardReference: boolean;
  isElainaCard: boolean;
}

export interface TheaterGenerateCgOptions {
  prompt?: string;
  negativePrompt?: string;
  force?: boolean;
  size?: string;
  quality?: string;
  provider?: string | null;
  model?: string | null;
  comfyWorkflowId?: string | null;
  useCardReference?: boolean;
}

export interface TheaterGenerateCgResponse {
  status: "cache_hit" | "generated" | "unconfigured";
  imagePath?: string | null;
  prompt?: string | null;
  provider?: string | null;
  model?: string | null;
  detail?: string | null;
}

export interface TheaterTtsCuratedPreset {
  id: string;
  label: string;
  group: "narration" | "dialogue";
  expr: string;
}

export interface TheaterTtsVoicesResponse {
  ok: boolean;
  providerId: string;
  ready: boolean;
  remoteProxy?: boolean;
  pcOnline?: boolean;
  bundleDir?: string | null;
  error?: string | null;
  defaultNarratorVoice: string;
  defaultDialogueVoice: string;
  curatedPresets: TheaterTtsCuratedPreset[];
  voices: string[];
  indexTts25?: TheaterIndexTts25Metadata;
}

export interface TheaterSyncPingResponse {
  ok: boolean;
  online: boolean;
  paired: boolean;
  remoteTts: boolean;
  deviceName?: string | null;
  error?: string | null;
}

export interface TheaterSyncConfig {
  deviceId: string;
  lanEnabled: boolean;
  lanPort: number;
  lanUrl: string;
  lanToken: string;
  webdavEnabled: boolean;
  webdavUrl: string;
  webdavUsername: string;
  webdavPassword?: string;
  webdavPasswordSet?: boolean;
  syncApiKeys: boolean;
  autoSyncOnFinish: boolean;
  lastSyncAt?: string | null;
  lastSyncSummary?: string | null;
}

export interface TheaterLanSyncServerStatus {
  running: boolean;
  port: number;
  pairingToken: string;
  urls: string[];
  pairingUri: string;
}

export interface TheaterSyncStatusResponse {
  ok: boolean;
  deviceId: string;
  config: TheaterSyncConfig;
  lanServer?: TheaterLanSyncServerStatus | null;
  localCounts: {
    cards: number;
    sessions: number;
    presets: number;
    worldbooks: number;
  };
}

export interface TheaterSyncReport {
  ok: boolean;
  target: string;
  pulledCards: number;
  pushedCards: number;
  pulledAvatars: number;
  mergedSessions: number;
  preservedBranches: number;
  syncedConfigBundle: boolean;
  syncedAt: string;
  message: string;
}
