import { commandBus, dispatchProtocolPayload } from "./commandBus";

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

export const THEATER_LOREBOOK_POSITION_OPTIONS: Array<{
  value: TheaterLorebookPosition;
  label: string;
}> = [
  { value: "before_char", label: "角色设定前" },
  { value: "after_char", label: "角色设定后" },
  { value: "an_top", label: "作者注释前" },
  { value: "an_bottom", label: "作者注释后" },
  { value: "em_top", label: "示例对话前" },
  { value: "em_bottom", label: "示例对话后" },
  { value: "at_depth", label: "对话深度 @D" },
  { value: "outlet", label: "Outlet 命名出口" },
];

export const THEATER_LOREBOOK_POSITION_LABELS: Record<TheaterLorebookPosition, string> = {
  before_char: "角色设定前",
  after_char: "角色设定后",
  an_top: "作者注释前",
  an_bottom: "作者注释后",
  em_top: "示例对话前",
  em_bottom: "示例对话后",
  at_depth: "对话深度 @D",
  outlet: "Outlet 命名出口",
};

export const THEATER_LOREBOOK_POSITION_SHORT_LABELS: Record<TheaterLorebookPosition, string> = {
  before_char: "角色前",
  after_char: "角色后",
  an_top: "注前",
  an_bottom: "注后",
  em_top: "例前",
  em_bottom: "例后",
  at_depth: "深度 @D",
  outlet: "Outlet",
};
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

export function isSPresetRequestActive(preset: TheaterPreset | null | undefined): boolean {
  if (!preset || preset.spresetEnabled === false || !preset.spreset) return false;
  const sp = preset.spreset;
  return (
    (sp.finalRequestProcessing?.enabled && Boolean(sp.finalRequestProcessing.script?.trim())) ||
    Boolean(sp.chatSquash?.enabled) ||
    Object.values(sp.toolBindings ?? {}).some((t) => t.enabled)
  );
}

export function isSPresetOutputActive(preset: TheaterPreset | null | undefined): boolean {
  if (!preset || preset.spresetEnabled === false || !preset.spreset) return false;
  const op = preset.spreset.outputPreprocessing;
  if (!op?.enabled) return false;
  return (
    Boolean(op.script?.trim()) ||
    Boolean(op.consumeToolCalls && op.toolCallFormatter?.enabled && op.toolCallFormatter.script?.trim())
  );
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

export function resolveEffectivePresetCapabilities(
  preset: Pick<TheaterPreset, "builtin" | "capabilities"> | null | undefined,
): TheaterPresetPromptCapabilities {
  if (preset?.capabilities) {
    return { ...preset.capabilities };
  }
  const builtin = Boolean(preset?.builtin);
  return {
    injectStageProtocol: builtin,
    wrapMarkerHeaders: builtin,
    preferRawHistory: !builtin,
    sinkDynamicLoreToTail: builtin,
  };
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

export const WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD = 16;
export const WORLD_LAWS_MAX_PER_CARD = 12;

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
  truncatedEntryCount: number;
  estimatedInputTokens: number;
  budgetTokens: number;
  outputMaxTokens: number;
  targetLawsMin: number;
  targetLawsMax: number;
  coveragePct: number;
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

export function formatTheaterLedgerAmount(
  amount: number,
  unit: string,
  scale = 0,
): string {
  const safeScale = Number.isFinite(scale) && scale > 0 ? Math.min(6, Math.trunc(scale)) : 0;
  const numeric = safeScale > 0 ? amount / 10 ** safeScale : amount;
  const formatted = numeric.toLocaleString("en-US", {
    minimumFractionDigits: safeScale > 0 ? safeScale : 0,
    maximumFractionDigits: safeScale,
  });
  const trimmedUnit = unit.trim();
  return trimmedUnit ? `${formatted} ${trimmedUnit}` : formatted;
}

export function formatTheaterLedgerQuantity(
  quantity: TheaterLedgerQuantityState | null | undefined,
  unit: string,
  fallbackScale = 0,
): string {
  if (!quantity || quantity.kind !== "known") {
    return "未知";
  }
  const scale = typeof quantity.scale === "number" ? quantity.scale : fallbackScale;
  return formatTheaterLedgerAmount(quantity.amount, unit, scale);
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

export interface TheaterBranchPersonaState {
  entries: TheaterPersonaDossierEntry[];
  taskBookmarks: Record<string, string>;
  lastRunAt?: number | null;
  lastError?: string | null;
}

export type TheaterMindAxis = "field" | "ontology" | "epistemology" | "teleology";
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
  | "resolve_conflict";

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

export function resolveActiveBranchPersonaState(
  session: TheaterSession | null | undefined,
  targetNodeId?: string | null,
): TheaterBranchPersonaState | null {
  if (!session?.branchPersonaDossiers) return null;
  const dossiers = session.branchPersonaDossiers;
  const nodes = session.storyNodes ?? [];
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const visited = new Set<string>();
  const ancestorIds = new Set<string>();
  let curId: string | null | undefined = targetNodeId ?? session.activeLeafId;
  let hit: TheaterBranchPersonaState | null = null;
  while (curId && !visited.has(curId)) {
    visited.add(curId);
    ancestorIds.add(curId);
    if (!hit && dossiers[curId]) {
      hit = dossiers[curId];
    }
    curId = byId.get(curId)?.parentId;
  }
  const resolved = hit ?? dossiers["__root__"] ?? dossiers["root"] ?? null;
  if (!resolved) return null;
  if (targetNodeId !== undefined && targetNodeId !== null) {
    return {
      ...resolved,
      entries: (resolved.entries ?? []).filter(
        (entry) =>
          entry.enabled &&
          (!entry.sourceNodeId || ancestorIds.has(entry.sourceNodeId)),
      ),
    };
  }
  return resolved;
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

export function resolveActiveBranchUniversalState(
  session: TheaterSession | null | undefined,
  targetNodeId?: string | null,
): TheaterUniversalWorldState | null {
  if (!session?.branchUniversalStates) return null;
  const states = session.branchUniversalStates;
  const nodes = session.storyNodes ?? [];
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const visited = new Set<string>();
  let curId: string | null | undefined = targetNodeId ?? session.activeLeafId;
  while (curId && !visited.has(curId)) {
    visited.add(curId);
    const hit = states[curId];
    if (hit) return hit;
    curId = byId.get(curId)?.parentId;
  }
  return states["__root__"] ?? states["root"] ?? null;
}

const UNIVERSAL_THEME_XIANXIA_KEYWORDS = [
  "修仙",
  "仙侠",
  "武侠",
  "古风",
  "古代",
  "灵气",
  "灵力",
  "宗门",
  "筑基",
  "金丹",
  "元婴",
  "化神",
  "渡劫",
  "飞升",
  "江湖",
  "剑修",
  "御剑",
  "炼丹",
  "法宝",
  "经脉",
  "师尊",
  "师兄",
  "师妹",
  "道友",
  "道侣",
  "魔尊",
  "仙界",
  "皇宫",
  "朝堂",
  "宫廷",
  "王爷",
  "公主",
  "丞相",
  "府邸",
  "侠客",
  "汉服",
  "长安",
  "仙途",
  "xianxia",
  "wuxia",
  "cultivation",
  "cultivator",
  "immortal sect",
  "martial arts",
  "ancient china",
];

const UNIVERSAL_THEME_FANTASY_KEYWORDS = [
  "西幻",
  "奇幻",
  "魔法",
  "魔力",
  "魔导",
  "魔药",
  "魔女",
  "圣女",
  "精灵",
  "龙族",
  "骑士",
  "王国",
  "帝国",
  "圣殿",
  "教会",
  "魔王",
  "勇者",
  "冒险者",
  "公会",
  "地下城",
  "地城",
  "炼金",
  "咒语",
  "恶魔",
  "天使",
  "吸血鬼",
  "兽人",
  "异世界",
  "领主",
  "贵族",
  "城堡",
  "魔石",
  "剑与魔法",
  "fantasy",
  "magic",
  "mana",
  "sorcerer",
  "wizard",
  "witch",
  "grimoire",
  "elf",
  "dragon",
  "knight",
  "guild",
  "dungeon",
  "kingdom",
  "isekai",
];

const UNIVERSAL_THEME_MODERN_KEYWORDS = [
  "现代",
  "都市",
  "校园",
  "日常",
  "公寓",
  "咖啡馆",
  "办公室",
  "公司",
  "地铁",
  "手机",
  "微信",
  "医院",
  "警局",
  "侦探",
  "大学",
  "高中",
  "写字楼",
  "便利店",
  "赛博",
  "科幻",
  "modern",
  "urban",
  "contemporary",
  "slice of life",
  "school",
  "apartment",
  "office",
  "cyberpunk",
  "sci-fi",
];

export function inferUniversalStatusTheme(
  card?: TheaterCharacterCard | null,
  worldbooks?: TheaterWorldbook[] | null,
): TheaterUniversalResolvedTheme {
  const parts: string[] = [];
  if (card) {
    if (card.name) parts.push(card.name);
    if (Array.isArray(card.tags) && card.tags.length > 0) {
      parts.push(card.tags.join(" "));
      // Give tags higher signal weight by including twice.
      parts.push(card.tags.join(" "));
    }
    if (card.description) parts.push(card.description.slice(0, 1600));
    if (card.personality) parts.push(card.personality.slice(0, 600));
    if (card.scenario) parts.push(card.scenario.slice(0, 1200));
    if (card.firstMes) parts.push(card.firstMes.slice(0, 800));
  }
  if (Array.isArray(worldbooks)) {
    for (const wb of worldbooks.slice(0, 6)) {
      if (wb.name) parts.push(wb.name);
      if (wb.description) parts.push(wb.description.slice(0, 400));
      if (Array.isArray(wb.tags) && wb.tags.length > 0) parts.push(wb.tags.join(" "));
      for (const entry of (wb.entries ?? []).slice(0, 12)) {
        if (entry.name) parts.push(entry.name);
        if (Array.isArray(entry.keys) && entry.keys.length > 0) {
          parts.push(entry.keys.slice(0, 6).join(" "));
        }
      }
    }
  }

  const corpus = parts.join(" \n ").toLowerCase();
  if (!corpus.trim()) return "modern";

  const countHits = (keywords: string[]): number => {
    let score = 0;
    for (const kw of keywords) {
      if (corpus.includes(kw)) score += 1;
    }
    return score;
  };

  const xianxiaScore = countHits(UNIVERSAL_THEME_XIANXIA_KEYWORDS);
  const fantasyScore = countHits(UNIVERSAL_THEME_FANTASY_KEYWORDS);
  const modernScore = countHits(UNIVERSAL_THEME_MODERN_KEYWORDS);

  if (xianxiaScore > 0 && xianxiaScore >= fantasyScore && xianxiaScore >= modernScore) {
    return "xianxia";
  }
  if (fantasyScore > 0 && fantasyScore > xianxiaScore && fantasyScore >= modernScore) {
    return "fantasy";
  }
  return "modern";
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

export const MANAGED_COLAB_PROVIDER_ID = "__colab_comfy__";
export const MANAGED_COLAB_WORKFLOW_ID = "colab_anima_managed";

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

export function findMatchingModelProfile(
  profiles: TheaterModelProfile[] | undefined,
  provider?: string | null,
  model?: string | null,
): TheaterModelProfile | null {
  if (!profiles || profiles.length === 0) return null;
  const prov = (provider ?? "").trim().toLowerCase();
  const mod = (model ?? "").trim().toLowerCase();
  if (!mod) return null;
  if (prov) {
    const exact = profiles.find(
      (p) => p.provider.trim().toLowerCase() === prov && p.model.trim().toLowerCase() === mod,
    );
    if (exact) return exact;
  }
  return (
    profiles.find((p) => !p.provider.trim() && p.model.trim().toLowerCase() === mod) ?? null
  );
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

export function resolveCardExpressionSprite(
  card: Pick<TheaterCharacterCard, "avatarPath" | "expressionSprites"> | null | undefined,
  emotion?: string | null,
): string | null {
  if (!card) return null;
  const sprites = card.expressionSprites ?? {};
  const key = (emotion ?? "").trim().toLowerCase();
  if (key && sprites[key]) return sprites[key];
  const aliasMap: Record<string, string[]> = {
    gentle: ["gentle", "warm", "smile", "neutral", "normal"],
    happy: ["happy", "joy", "smile", "excited"],
    shy: ["shy", "embarrassed", "blush"],
    embarrassed: ["embarrassed", "shy", "blush"],
    blush: ["blush", "shy", "embarrassed"],
    sad: ["sad", "sorrow", "cry", "sigh"],
    sigh: ["sigh", "sad", "calm"],
    angry: ["angry", "annoyed", "mad"],
    surprised: ["surprised", "shock", "shocked"],
    teasing: ["teasing", "smug", "proud", "happy"],
    proud: ["proud", "smug", "happy"],
    smug: ["smug", "teasing", "proud"],
    calm: ["calm", "neutral", "normal", "gentle"],
  };
  for (const candidate of aliasMap[key] ?? []) {
    if (sprites[candidate]) return sprites[candidate];
  }
  return sprites.neutral ?? sprites.normal ?? sprites.calm ?? card.avatarPath ?? null;
}

export function inferTheaterWeather(
  lighting?: string | null,
  bgmMood?: string | null,
  sceneTag?: string | null,
): TheaterWeatherKind {
  const key = `${sceneTag ?? ""} ${lighting ?? ""} ${bgmMood ?? ""}`.toLowerCase();
  if (key.includes("snow") || key.includes("blizzard")) return "snow";
  if (key.includes("rain") || key.includes("storm")) return "rain";
  if (key.includes("fire") || key.includes("hearth") || key.includes("ember")) return "embers";
  if (key.includes("sakura") || key.includes("cherry") || key.includes("petal")) return "sakura";
  if (key.includes("library") || key.includes("dusk") || key.includes("morning")) return "dust";
  return "none";
}

export function mapTheaterEmotionToMascotMood(emotion?: string | null): string {
  switch ((emotion ?? "").trim().toLowerCase()) {
    case "happy":
      return "Happy";
    case "teasing":
      return "Teasing";
    case "surprised":
      return "Curious";
    case "shy":
      return "Embarrassed";
    case "sad":
      return "Sigh";
    case "angry":
      return "Angry";
    case "proud":
      return "Proud";
    case "smug":
      return "Smug";
    case "gentle":
    case "calm":
    default:
      return "Normal";
  }
}

export function mapTheaterCameraToStageCue(
  camera?: TheaterCameraCue | null,
): "center" | "focus_speaker" | "close_up" | "wide" | "shake" {
  switch (camera) {
    case "close_up":
      return "close_up";
    case "wide":
      return "wide";
    case "shake":
      return "shake";
    case "focus_speaker":
      return "focus_speaker";
    case "center":
    default:
      return "center";
  }
}

export const THEATER_PERSONA_CARD_NATIVE_ID = "__card_native__";

export function isTheaterNarratorSpeaker(speakerId?: string | null): boolean {
  const trimmed = (speakerId ?? "").trim().toLowerCase();
  return trimmed === "旁白" || trimmed === "narrator" || trimmed === "system";
}

function isMvuVariableUpdateDebugScriptLike(
  script: Pick<TheaterRegexScript, "name" | "findRegex">,
): boolean {
  const nameLower = (script.name ?? "").toLowerCase();
  const findLower = (script.findRegex ?? "").toLowerCase();
  if (findLower.includes("statusplaceholderimpl")) return false;
  const targetsUpdateTag =
    /<\s*\(?\s*(?:global)?update(?:\(\?:)?variable|<jsonpatch\b/i.test(findLower) ||
    findLower.includes("update(?:variable)?") ||
    findLower.includes("updatevariable");
  if (!targetsUpdateTag) return false;
  const looksStatus =
    findLower.includes("状态栏") ||
    findLower.includes("状态面板") ||
    findLower.includes("statusbar") ||
    findLower.includes("status_bar") ||
    nameLower.includes("状态栏") ||
    nameLower.includes("状态面板");
  return (
    nameLower.includes("变量更新") ||
    nameLower.includes("updatevariable") ||
    !looksStatus
  );
}

function looksLikeStructuredInlineHtmlUi(text: string): boolean {
  if (!text || !text.includes("<")) return false;
  // Structured multi-cell HTML table UI (e.g. stat sheets, schedules, inventory grids).
  if (/<table\b[^>]*>[\s\S]*?<tr\b[^>]*>[\s\S]*?<t[dh]\b/i.test(text)) {
    return true;
  }
  // Container/block HTML elements carrying inline layout or card box-model CSS.
  const blockStyleRe =
    /<(?:div|section|article|aside|header|footer|nav|main|fieldset|table|details)\b[^>]*\bstyle\s*=\s*(?:"([^"]+)"|'([^']+)')/gi;
  let blockStyledCount = 0;
  let m: RegExpExecArray | null;
  while ((m = blockStyleRe.exec(text)) !== null) {
    const styleVal = (m[1] ?? m[2] ?? "").toLowerCase();
    if (!styleVal.trim()) continue;
    blockStyledCount += 1;
    // Explicit flex/grid/table layout on a container tag is a strong light-frontend signal.
    if (/\bdisplay\s*:\s*(?:inline-)?(?:flex|grid|table)\b/i.test(styleVal)) {
      return true;
    }
    // Box-model / visual card properties (require >= 2 distinct cues to avoid false-positiving a single margin/color div).
    const visualCueMatches = styleVal.match(
      /\b(?:background(?:-color|-image)?|linear-gradient|radial-gradient|border(?:-radius|-left|-right|-top|-bottom)?|padding|box-shadow|backdrop-filter|grid-template|flex-direction|justify-content|align-items|gap|max-width|min-width|width)\s*:/gi,
    );
    if (visualCueMatches && visualCueMatches.length >= 2) {
      return true;
    }
  }
  // Multi-element inline-styled block structure (e.g. nested styled cards / HUD strips).
  if (blockStyledCount >= 2) {
    return true;
  }
  // Styled block wrapping embedded media/interactive elements (`<img>`, `<svg>`, `<button>`).
  if (
    blockStyledCount >= 1 &&
    /<(?:img|svg|button|progress|meter)\b/i.test(text)
  ) {
    return true;
  }
  return false;
}

function looksLikeCardHtmlWidgetScript(script: TheaterRegexScript): boolean {
  if (!script.enabled || !script.markdownOnly || script.promptOnly) return false;
  if (isMvuVariableUpdateDebugScriptLike(script)) return false;
  if (script.placement && script.placement.length > 0 && !script.placement.includes("ai_output")) {
    return false;
  }
  const rep = (script.replaceString ?? "").toLowerCase();
  if (!rep.trim()) return false;
  if (
    rep.includes("<!doctype") ||
    rep.includes("<html") ||
    rep.includes("<script") ||
    rep.includes("<style") ||
    rep.includes("<iframe") ||
    rep.includes("```html") ||
    rep.includes("```htm")
  ) {
    return true;
  }
  if (looksLikeStructuredInlineHtmlUi(script.replaceString ?? "")) {
    return true;
  }
  const combined = `${script.name ?? ""} ${script.findRegex ?? ""}`.toLowerCase();
  const isStatusPlaceholder =
    combined.includes("statusplaceholderimpl") ||
    combined.includes("状态栏") ||
    combined.includes("状态面板") ||
    combined.includes("statusbar") ||
    combined.includes("status_bar");
  return (
    isStatusPlaceholder &&
    (rep.includes("<div") || rep.includes("<table") || rep.includes("<svg"))
  );
}

function looksLikeRawEmbeddedHtmlFrontend(text: string | null | undefined): boolean {
  if (!text) return false;
  const lower = text.toLowerCase();
  if (
    lower.includes("<!doctype html") ||
    /<html[\s>]/i.test(text) ||
    /<script[\s>]/i.test(text) ||
    /<iframe[\s>]/i.test(text)
  ) {
    return true;
  }
  if (/<style[\s>][\s\S]*?<\/style>/i.test(text) && /<(?:div|section|table|main|article|form|button)\b/i.test(text)) {
    return true;
  }
  const fencedHtmlMatch = text.match(/```(?:html|htm)\s*\r?\n([\s\S]*?)```/i);
  if (fencedHtmlMatch) {
    const inner = fencedHtmlMatch[1].toLowerCase();
    if (
      inner.includes("<!doctype") ||
      inner.includes("<html") ||
      inner.includes("<style") ||
      inner.includes("<script") ||
      inner.includes("<div") ||
      inner.includes("<table")
    ) {
      return true;
    }
  }
  if (looksLikeStructuredInlineHtmlUi(text)) {
    return true;
  }
  return false;
}

/**
 * Deterministic `Auto` detector for card-authored HTML/CSS/JS frontends.
 * Plain-text cards, MVU-only cards, and presets with simple `<details>`/`<div>` prose badges
 * resolve to `false` (Grimoire), while light- and heavy-frontend cards resolve to `true`.
 */
export function detectCardHasTavernFrontend(params: {
  card?: Pick<
    TheaterCharacterCard,
    "firstMes" | "alternateGreetings" | "regexScripts" | "hasTavernFrontend"
  > | null;
  turnRawOutput?: string | null;
  turnDisplayText?: string | null;
}): boolean {
  if (params.card?.hasTavernFrontend) {
    return true;
  }
  const cardScripts = params.card?.regexScripts ?? [];
  if (cardScripts.some(looksLikeCardHtmlWidgetScript)) {
    return true;
  }
  if (
    looksLikeRawEmbeddedHtmlFrontend(params.turnRawOutput) ||
    looksLikeRawEmbeddedHtmlFrontend(params.turnDisplayText)
  ) {
    return true;
  }
  if (looksLikeRawEmbeddedHtmlFrontend(params.card?.firstMes)) {
    return true;
  }
  for (const alt of params.card?.alternateGreetings ?? []) {
    if (looksLikeRawEmbeddedHtmlFrontend(alt)) {
      return true;
    }
  }
  return false;
}

export function resolveTheaterRenderPipeline(params: {
  preferredMode?: TheaterRenderMode | null;
  card?: Pick<TheaterCharacterCard, "firstMes" | "alternateGreetings" | "regexScripts"> | null;
  turnRawOutput?: string | null;
  turnDisplayText?: string | null;
}): TheaterResolvedRenderPipeline {
  if (params.preferredMode === "grimoire") return "grimoire";
  if (params.preferredMode === "tavern_compat") return "tavern_compat";
  return detectCardHasTavernFrontend(params) ? "tavern_compat" : "grimoire";
}

export interface TheaterTtsCuratedPreset {
  id: string;
  label: string;
  group: "narration" | "dialogue";
  expr: string;
}

export interface TheaterIndexTts25SampleRefAudio {
  label: string;
  path: string;
}

export interface TheaterIndexTts25EmotionPreset {
  id: string;
  label: string;
  emoAlpha: number;
  emoVector: number[];
}

export interface TheaterIndexTts25Metadata {
  providerId: string;
  ready: boolean;
  bundleDir?: string | null;
  defaultRefAudioPath?: string | null;
  sampleRefAudios: TheaterIndexTts25SampleRefAudio[];
  emotionLabels: string[];
  emotionPresets: TheaterIndexTts25EmotionPreset[];
}

export const DEFAULT_INDEXTTS25_EMOTION_LABELS: string[] = [
  "开心",
  "愤怒",
  "悲伤",
  "恐惧",
  "厌恶",
  "低落",
  "惊喜",
  "平静",
];

export const DEFAULT_INDEXTTS25_EMOTION_PRESETS: TheaterIndexTts25EmotionPreset[] = [
  { id: "neutral", label: "自然原声", emoAlpha: 0.0, emoVector: [0, 0, 0, 0, 0, 0, 0, 0] },
  { id: "gentle", label: "温柔轻语", emoAlpha: 0.65, emoVector: [0.15, 0, 0, 0, 0, 0.1, 0, 0.65] },
  { id: "teasing", label: "俏皮挑逗", emoAlpha: 0.7, emoVector: [0.55, 0, 0, 0, 0, 0, 0.25, 0] },
  { id: "shy_flustered", label: "羞怯微颤", emoAlpha: 0.7, emoVector: [0.15, 0, 0, 0.25, 0, 0, 0.45, 0] },
  { id: "melancholy", label: "低落委屈", emoAlpha: 0.7, emoVector: [0, 0, 0.45, 0, 0, 0.5, 0, 0] },
  { id: "intense", label: "冷厉压迫", emoAlpha: 0.7, emoVector: [0, 0.65, 0, 0, 0.2, 0, 0, 0] },
];

export interface TheaterTtsVoicesResponse {
  ok: boolean;
  providerId: string;
  ready: boolean;
  bundleDir?: string | null;
  error?: string | null;
  defaultNarratorVoice: string;
  defaultDialogueVoice: string;
  curatedPresets: TheaterTtsCuratedPreset[];
  voices: string[];
  indexTts25?: TheaterIndexTts25Metadata;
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

/**
 * Reconstruct the active linear `TheaterTurn[]` timeline from `storyNodes` + `activeLeafId`,
 * matching Rust `TheaterSession::path_node_refs` + `TheaterSession::turns_for_node_refs` verbatim:
 * - Linear `Map<string, TheaterStoryNode>` with first-match duplicate-ID semantics.
 * - Walks `activeLeafId -> parentId` with a `Set<string>` cycle guard, then reverses to root->leaf order.
 * - Emits a `user` turn whenever `node.userInput != null` or `node.userAttachments` is non-empty.
 * - Emits the `stage` turn with `id: node.id`, `statData: node.statData ?? node.stageTurn.statData ?? null`,
 *   and inherits `node.extra` onto `stage.extra` when `stage.extra` is empty and `node.userInput == null`.
 */
export function deriveTurnsFromStoryNodes(
  storyNodes: TheaterStoryNode[],
  activeLeafId?: string | null,
): TheaterTurn[] {
  if (!activeLeafId || !Array.isArray(storyNodes) || storyNodes.length === 0) {
    return [];
  }

  const byId = new Map<string, TheaterStoryNode>();
  for (const node of storyNodes) {
    if (!byId.has(node.id)) {
      byId.set(node.id, node);
    }
  }

  const visited = new Set<string>();
  const revPath: TheaterStoryNode[] = [];
  let cursor: string | null | undefined = activeLeafId;
  while (cursor && !visited.has(cursor)) {
    const node = byId.get(cursor);
    if (!node) break;
    visited.add(cursor);
    revPath.push(node);
    cursor = node.parentId;
  }
  revPath.reverse();

  const out: TheaterTurn[] = [];
  for (const node of revPath) {
    const hasUserInput = node.userInput !== null && node.userInput !== undefined;
    const hasUserAttachments =
      Array.isArray(node.userAttachments) && node.userAttachments.length > 0;
    const nodeExtra =
      node.extra && typeof node.extra === "object" && Object.keys(node.extra).length > 0
        ? node.extra
        : undefined;

    if (hasUserInput || hasUserAttachments) {
      out.push({
        id: `user_${node.id}`,
        role: "user",
        userInput: node.userInput ?? null,
        userAttachments: hasUserAttachments ? [...(node.userAttachments ?? [])] : [],
        beats: [],
        suggestedActions: [],
        backgroundPath: node.stageTurn.backgroundPath ?? null,
        cgPath: null,
        cgPrompt: null,
        inlineIllustrations: [],
        thinkingText: null,
        metrics: null,
        rawOutput: null,
        statData: null,
        extra: nodeExtra ? { ...nodeExtra } : {},
        createdAt: node.createdAt,
      });
    }

    const stageHasExtra = Boolean(
      node.stageTurn.extra &&
        typeof node.stageTurn.extra === "object" &&
        Object.keys(node.stageTurn.extra).length > 0,
    );
    const stageExtra =
      !stageHasExtra && !hasUserInput && nodeExtra
        ? { ...nodeExtra }
        : node.stageTurn.extra;

    out.push({
      ...node.stageTurn,
      id: node.id,
      statData: node.statData ?? node.stageTurn.statData ?? null,
      ...(stageExtra !== undefined ? { extra: stageExtra } : {}),
    });
  }

  return out;
}

function cloneJsonValue<T>(value: T): T {
  if (value === null || typeof value !== "object") {
    return value;
  }
  if (Array.isArray(value)) {
    return value.map((item) => cloneJsonValue(item)) as unknown as T;
  }
  const src = value as Record<string, unknown>;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(src)) {
    out[k] = cloneJsonValue(v);
  }
  return out as T;
}

function resolveIpcBlobRefs(
  value: unknown,
  blobs: Record<string, unknown>,
): unknown {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return value;
  }
  const obj = value as Record<string, unknown>;
  const keys = Object.keys(obj);
  if (
    keys.length === 1 &&
    keys[0] === "$elainaBlobRef" &&
    typeof obj.$elainaBlobRef === "string" &&
    Object.prototype.hasOwnProperty.call(blobs, obj.$elainaBlobRef)
  ) {
    return cloneJsonValue(blobs[obj.$elainaBlobRef]);
  }
  let changed = false;
  const out: Record<string, unknown> = {};
  for (const key of keys) {
    const child = obj[key];
    const resolved = resolveIpcBlobRefs(child, blobs);
    if (resolved !== child) {
      changed = true;
    }
    out[key] = resolved;
  }
  return changed ? out : obj;
}

function hydrateIpcDedupBlobs(session: TheaterSession): TheaterSession {
  const raw = session as TheaterSession & {
    ipcDedupBlobs?: Record<string, unknown>;
    chatMetadata?: Record<string, unknown>;
  };
  const blobs = raw.ipcDedupBlobs;
  if (!blobs || typeof blobs !== "object" || Array.isArray(blobs)) {
    return session;
  }
  const hasBlobs = Object.keys(blobs).length > 0;
  const { ipcDedupBlobs: _stripped, ...rest } = raw;
  if (!hasBlobs) {
    return rest as TheaterSession;
  }

  let nextChatMetadata = rest.chatMetadata;
  if (nextChatMetadata && typeof nextChatMetadata === "object") {
    nextChatMetadata = resolveIpcBlobRefs(nextChatMetadata, blobs) as Record<
      string,
      unknown
    >;
  }

  let nextStoryNodes = rest.storyNodes;
  if (Array.isArray(nextStoryNodes) && nextStoryNodes.length > 0) {
    let anyNodeChanged = false;
    const mapped = nextStoryNodes.map((node) => {
      const nodeAny = node as TheaterStoryNode & {
        chatMetadata?: Record<string, unknown> | null;
      };
      const resolvedCm =
        nodeAny.chatMetadata && typeof nodeAny.chatMetadata === "object"
          ? (resolveIpcBlobRefs(nodeAny.chatMetadata, blobs) as Record<
              string,
              unknown
            >)
          : nodeAny.chatMetadata;
      const resolvedExtra =
        nodeAny.extra && typeof nodeAny.extra === "object"
          ? (resolveIpcBlobRefs(nodeAny.extra, blobs) as Record<
              string,
              unknown
            >)
          : nodeAny.extra;
      if (
        resolvedCm !== nodeAny.chatMetadata ||
        resolvedExtra !== nodeAny.extra
      ) {
        anyNodeChanged = true;
        return {
          ...nodeAny,
          ...(resolvedCm !== undefined ? { chatMetadata: resolvedCm } : {}),
          ...(resolvedExtra !== undefined ? { extra: resolvedExtra } : {}),
        };
      }
      return node;
    });
    if (anyNodeChanged) {
      nextStoryNodes = mapped;
    }
  }

  return {
    ...rest,
    ...(nextChatMetadata !== undefined
      ? { chatMetadata: nextChatMetadata }
      : {}),
    ...(nextStoryNodes !== undefined ? { storyNodes: nextStoryNodes } : {}),
  } as TheaterSession;
}

/**
 * Ensures any `TheaterSession` returned from IPC has:
 * 1) Transport-level `ipcDedupBlobs` (`{ "$elainaBlobRef": "bN" }`) transparently restored
 *    across `chatMetadata`, `storyNodes[*].chatMetadata`, and `storyNodes[*].extra`.
 * 2) Derived `turns` populated from `storyNodes` whenever IPC omitted redundant `turns`
 *    (`turnsDerivedFromStoryNodes` or empty `turns`).
 */
export function hydrateDerivedSessionTurns(session: TheaterSession): TheaterSession {
  if (!session || typeof session !== "object") return session;
  const resolvedSession = hydrateIpcDedupBlobs(session);
  const storyNodes = resolvedSession.storyNodes;
  if (
    Array.isArray(storyNodes) &&
    storyNodes.length > 0 &&
    (resolvedSession.turnsDerivedFromStoryNodes ||
      !Array.isArray(resolvedSession.turns) ||
      resolvedSession.turns.length === 0)
  ) {
    const effectiveLeafId =
      resolvedSession.activeLeafId ?? storyNodes[storyNodes.length - 1]?.id ?? null;
    return {
      ...resolvedSession,
      turns: deriveTurnsFromStoryNodes(storyNodes, effectiveLeafId),
    };
  }
  return resolvedSession;
}

function hydrateSessionEnvelope<T extends { session?: TheaterSession | null }>(res: T): T {
  if (!res || typeof res !== "object" || !res.session) return res;
  const hydrated = hydrateDerivedSessionTurns(res.session);
  return hydrated === res.session ? res : { ...res, session: hydrated };
}

function hydrateSlashResponse(res: TheaterSlashExecuteResponse): TheaterSlashExecuteResponse {
  if (!res || typeof res !== "object") return res;
  const hydratedSession = res.session ? hydrateDerivedSessionTurns(res.session) : res.session;
  const hydratedTurnResponse = res.turnResponse
    ? hydrateSessionEnvelope(res.turnResponse)
    : res.turnResponse;
  if (hydratedSession === res.session && hydratedTurnResponse === res.turnResponse) {
    return res;
  }
  return {
    ...res,
    session: hydratedSession,
    turnResponse: hydratedTurnResponse,
  };
}

function attachOverrideTelemetryToPreparedRequest(
  opts?: TheaterPreparedRequestOverride,
): Record<string, unknown> | null | undefined {
  if (!opts) return undefined;
  const hasScriptMs = typeof opts.scriptMs === "number" && Number.isFinite(opts.scriptMs);
  const hasSpresetMsgs = Array.isArray(opts.spresetMessages) && opts.spresetMessages.length > 0;
  if (!hasScriptMs && !hasSpresetMsgs) {
    return opts.preparedRequest;
  }
  return {
    ...(opts.preparedRequest ?? {}),
    ...(hasScriptMs ? { scriptMs: Math.max(0, Math.round(opts.scriptMs!)) } : {}),
    ...(hasSpresetMsgs ? { spresetMessages: opts.spresetMessages } : {}),
  };
}

export const theaterApi = {
  getState: (opts?: { slim?: boolean; activeCardId?: string | null }) =>
    commandBus.getTheaterState<TheaterStateSnapshot>(opts),
  getCard: async (cardId: string): Promise<TheaterCharacterCard> => {
    const res = await commandBus.getTheaterCard<
      { ok?: boolean; card?: TheaterCharacterCard } | TheaterCharacterCard
    >(cardId);
    if (res && typeof res === "object" && "card" in res && res.card) {
      return res.card;
    }
    if (res && typeof res === "object" && "id" in res && typeof res.id === "string") {
      return res as TheaterCharacterCard;
    }
    throw new Error(`Card not found: ${cardId}`);
  },
  getPreset: async (presetId: string): Promise<TheaterPreset> => {
    const res = await commandBus.getTheaterPreset<
      { ok?: boolean; preset?: TheaterPreset } | TheaterPreset
    >(presetId);
    const preset =
      res && typeof res === "object" && "preset" in res && res.preset
        ? res.preset
        : res && typeof res === "object" && "id" in res && typeof res.id === "string"
          ? (res as TheaterPreset)
          : null;
    if (!preset) {
      throw new Error(`Preset not found: ${presetId}`);
    }
    return {
      ...preset,
      slim: false,
      promptCount: preset.promptCount ?? preset.prompts?.length ?? 0,
      regexCount: preset.regexCount ?? preset.regexScripts?.length ?? 0,
      helperScriptCount: preset.helperScriptCount ?? preset.tavernHelperScripts?.length ?? 0,
    };
  },
  getWorldbook: async (worldbookId: string): Promise<TheaterWorldbook> => {
    const res = await commandBus.getTheaterWorldbook<
      { ok?: boolean; worldbook?: TheaterWorldbook } | TheaterWorldbook
    >(worldbookId);
    const wb =
      res && typeof res === "object" && "worldbook" in res && res.worldbook
        ? res.worldbook
        : res && typeof res === "object" && "id" in res && typeof res.id === "string"
          ? (res as TheaterWorldbook)
          : null;
    if (!wb) {
      throw new Error(`Worldbook not found: ${worldbookId}`);
    }
    return {
      ...wb,
      slim: false,
      entryCount: wb.entryCount ?? wb.entries?.length ?? 0,
    };
  },
  getSession: (id: string) =>
    commandBus.getTheaterSession<TheaterSession>(id).then(hydrateDerivedSessionTurns),
  importCard: (contentBase64: string) =>
    commandBus.importTheaterCard<TheaterCharacterCard>(contentBase64),
  deleteCard: (cardId: string) => commandBus.deleteTheaterCard(cardId),
  createSession: (cardId: string, title?: string, greetingIndex?: number) =>
    commandBus
      .createTheaterSession<TheaterSession>(cardId, title, greetingIndex)
      .then(hydrateDerivedSessionTurns),
  deleteSession: (sessionId: string) => commandBus.deleteTheaterSession(sessionId),
  updateSettings: (
    sessionId: string,
    opts: {
      memoryScope?: TheaterMemoryScope;
      flowbackOptIn?: boolean;
      presetId?: string | null;
      worldbookIds?: string[];
      providerOverride?: string | null;
      modelOverride?: string | null;
      personaId?: string | null;
      userNameOverride?: string | null;
      authorNote?: string;
      authorNoteDepth?: number;
      authorNoteRole?: TheaterPromptRole;
      storySummary?: string;
      compaction?: TheaterCompactionSettings;
      streamOutput?: boolean;
      drawing?: TheaterDrawingConfig;
      playMode?: TheaterPlayMode;
      budgetTier?: TheaterBudgetTier;
      title?: string;
    },
  ) =>
    commandBus
      .updateTheaterSettings<TheaterSession>(sessionId, opts)
      .then(hydrateDerivedSessionTurns),
  savePersona: (persona: TheaterUserPersona) =>
    commandBus.saveTheaterPersona<TheaterUserPersona>(persona),
  deletePersona: (personaId: string) => commandBus.deleteTheaterPersona(personaId),
  setDefaultPersona: (personaId: string) => commandBus.setDefaultTheaterPersona(personaId),
  summarizeSession: (sessionId: string) =>
    commandBus
      .summarizeTheaterSession<{ session: TheaterSession; summary: string }>(sessionId)
      .then(hydrateSessionEnvelope),
  archiveBatch: (sessionId: string, opts?: { batchSize?: number; keepRecent?: number }) =>
    commandBus
      .archiveTheaterBatch<{ session: TheaterSession; entry: TheaterChronicleEntry }>(
        sessionId,
        opts,
      )
      .then(hydrateSessionEnvelope),
  consolidateChronicles: (sessionId: string) =>
    commandBus
      .consolidateTheaterChronicles<{
        session: TheaterSession;
        entry: TheaterChronicleEntry;
        replacedCount: number;
      }>(sessionId)
      .then(hydrateSessionEnvelope),
  updateChronicle: (
    sessionId: string,
    chronicleId: string,
    opts: { title?: string; content?: string; hideCoveredTurns?: boolean; enabled?: boolean },
  ) =>
    commandBus
      .updateTheaterChronicle<TheaterSession>(sessionId, chronicleId, opts)
      .then(hydrateDerivedSessionTurns),
  deleteChronicle: (sessionId: string, chronicleId: string) =>
    commandBus
      .deleteTheaterChronicle<TheaterSession>(sessionId, chronicleId)
      .then(hydrateDerivedSessionTurns),
  promoteChronicleToWorldbook: (
    sessionId: string,
    chronicleId: string,
    opts?: { entryName?: string; keys?: string[] },
  ) =>
    commandBus
      .promoteTheaterChronicleToWorldbook<{
        session: TheaterSession;
        worldbook: TheaterWorldbook;
        entry: TheaterLorebookEntry;
      }>(sessionId, chronicleId, opts)
      .then(hydrateSessionEnvelope),
  savePreset: (preset: TheaterPreset) => commandBus.saveTheaterPreset<TheaterPreset>(preset),
  deletePreset: (presetId: string) => commandBus.deleteTheaterPreset(presetId),
  setActivePreset: (presetId: string) => commandBus.setActiveTheaterPreset(presetId),
  importPreset: (contentJson: string, name?: string) =>
    commandBus.importTheaterPreset<TheaterPreset>(contentJson, name),
  exportPresetJson: (presetId: string) => commandBus.exportTheaterPresetJson(presetId),
  saveWorldbook: (worldbook: TheaterWorldbook) =>
    commandBus.saveTheaterWorldbook<TheaterWorldbook>(worldbook),
  deleteWorldbook: (worldbookId: string) => commandBus.deleteTheaterWorldbook(worldbookId),
  importWorldbook: (contentJson: string, name?: string) =>
    commandBus.importTheaterWorldbook<TheaterWorldbook>(contentJson, name),
  exportWorldbook: (worldbookId: string) => commandBus.exportTheaterWorldbook(worldbookId),
  testWorldbook: (worldbookId: string, sampleText: string) =>
    commandBus.testTheaterWorldbook<TheaterLorebookHitTrace[]>(worldbookId, sampleText),
  updateCardLorebook: (cardId: string, entries: TheaterLorebookEntry[]) =>
    commandBus.updateTheaterCardLorebook<TheaterCharacterCard>(cardId, entries),
  updateCardRegex: (cardId: string, scripts: TheaterRegexScript[]) =>
    commandBus.updateTheaterCardRegex<TheaterCharacterCard>(cardId, scripts),
  saveRegexScript: (script: TheaterRegexScript) =>
    commandBus.saveTheaterRegexScript<TheaterRegexScript>(script),
  deleteRegexScript: (scriptId: string) => commandBus.deleteTheaterRegexScript(scriptId),
  saveModelProfile: (profile: TheaterModelProfile) =>
    commandBus.saveTheaterModelProfile<TheaterModelProfile>(profile),
  deleteModelProfile: (profileId: string) => commandBus.deleteTheaterModelProfile(profileId),
  previewPrompt: (sessionId: string, text: string) =>
    commandBus.previewTheaterPrompt<TheaterPromptAssemblyTrace>(sessionId, text),
  updateCardVoice: (cardId: string, voiceBinding: TheaterVoiceBinding | null) =>
    commandBus.updateTheaterCardVoice<TheaterCharacterCard>(cardId, voiceBinding),
  setCardRenderMode: (cardId: string, renderMode: TheaterRenderMode) =>
    commandBus.setTheaterCardRenderMode<{
      cardId: string;
      renderMode: TheaterRenderMode;
      cardRenderModePrefs: Record<string, TheaterRenderMode>;
    }>(cardId, renderMode),
  setCardPresetPref: (cardId: string, presetId: string | null) =>
    commandBus.setTheaterCardPresetPref<{
      cardId?: string;
      presetId?: string | null;
      cardPresetPrefs?: Record<string, string>;
    }>(cardId, presetId),
  setCardPersonaPref: async (params: {
    cardId: string;
    personaId?: string | null;
    userNameOverride?: string | null;
    clear?: boolean;
    applyToSessionId?: string | null;
  }): Promise<{
    ok?: boolean;
    cardId: string;
    personaId?: string | null;
    userNameOverride?: string | null;
    cardPersonaPrefs?: Record<
      string,
      string | { personaId?: string | null; userNameOverride?: string | null } | null | undefined
    >;
    session?: TheaterSession | null;
  }> => {
    const res = await commandBus.theaterSetCardPersonaPref<{
      ok?: boolean;
      cardId: string;
      personaId?: string | null;
      userNameOverride?: string | null;
      cardPersonaPrefs?: Record<
        string,
        string | { personaId?: string | null; userNameOverride?: string | null } | null | undefined
      >;
      session?: TheaterSession | null;
    }>(params);
    if (res && typeof res === "object" && res.session) {
      return { ...res, session: hydrateDerivedSessionTurns(res.session) };
    }
    return res;
  },
  updateWorldInference: async (params: {
    sessionId: string;
    enabled: boolean;
  }): Promise<{ ok: boolean; session?: TheaterSession; worldInferenceEnabled: boolean }> => {
    const raw = await commandBus.theaterUpdateWorldInference<
      | { ok?: boolean; session?: TheaterSession; worldInferenceEnabled?: boolean }
      | TheaterSession
    >(params);
    if (raw && typeof raw === "object" && "session" in raw && raw.session) {
      const hydrated = hydrateDerivedSessionTurns(raw.session);
      return {
        ok: raw.ok ?? true,
        session: hydrated,
        worldInferenceEnabled:
          typeof raw.worldInferenceEnabled === "boolean"
            ? raw.worldInferenceEnabled
            : Boolean(hydrated.worldInferenceEnabled),
      };
    }
    if (raw && typeof raw === "object" && "id" in raw && "cardId" in raw) {
      const hydrated = hydrateDerivedSessionTurns(raw as TheaterSession);
      return {
        ok: true,
        session: hydrated,
        worldInferenceEnabled: Boolean(hydrated.worldInferenceEnabled),
      };
    }
    const obj = raw as { ok?: boolean; worldInferenceEnabled?: boolean } | null | undefined;
    return {
      ok: obj?.ok ?? true,
      worldInferenceEnabled:
        typeof obj?.worldInferenceEnabled === "boolean"
          ? obj.worldInferenceEnabled
          : params.enabled,
    };
  },
  setCardWorldRules: (params: { cardId: string; rules: WorldCuratedRule[] }) =>
    commandBus.theaterSetCardWorldRules<{
      ok?: boolean;
      cardId: string;
      rules: WorldCuratedRule[];
      cardWorldInferenceRules?: Record<string, WorldCuratedRule[]>;
    }>({
      cardId: params.cardId,
      rules: params.rules.slice(0, WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD),
    }),
  getCardWorldLaws: (
    cardId: string,
    opts?: { sessionId?: string | null; budgetTier?: TheaterBudgetTier | null },
  ) => commandBus.theaterGetCardWorldLaws<TheaterCardWorldLawsResponse>(cardId, opts),
  distillCardWorldLaws: (params: {
    cardId: string;
    sessionId?: string | null;
    forceRefresh?: boolean;
    budgetTier?: TheaterBudgetTier | null;
  }) => commandBus.theaterDistillCardWorldLaws<TheaterDistillCardWorldLawsResponse>(params),
  saveCardWorldLaws: (params: { cardId: string; laws: TheaterWorldLawItem[] }) =>
    commandBus.theaterSaveCardWorldLaws<TheaterSaveCardWorldLawsResponse>({
      cardId: params.cardId,
      laws: params.laws.slice(0, WORLD_LAWS_MAX_PER_CARD),
    }),
  getResourceLedger: (sessionId: string) =>
    commandBus.theaterGetResourceLedger<TheaterGetResourceLedgerResponse>(sessionId),
  applyLedgerOp: (params: {
    sessionId: string;
    receiptId: string;
    op: TheaterLedgerOp;
    note?: string;
  }) =>
    commandBus
      .theaterApplyLedgerOp<TheaterApplyLedgerOpResponse>(params)
      .then(hydrateSessionEnvelope),
  setTypographyGuide: (enabled: boolean) =>
    commandBus.setTheaterTypographyGuide<{ injectTypographyGuide: boolean }>(enabled),
  acquireAudioLease: () => commandBus.manageTheaterAudioLease("acquire"),
  releaseAudioLease: (token: number) => commandBus.manageTheaterAudioLease("release", token),
  getTtsVoices: async (): Promise<TheaterTtsVoicesResponse> => {
    const fallback: TheaterTtsVoicesResponse = {
      ok: true,
      providerId: "kokoro-zh-native",
      ready: true,
      bundleDir: null,
      error: null,
      defaultNarratorVoice: "zf_001",
      defaultDialogueVoice: "zf_003",
      curatedPresets: [
        { id: "narrator_clear", label: "清润旁白", group: "narration", expr: "zf_001" },
        { id: "narrator_warm", label: "温润叙事", group: "narration", expr: "zf_002*0.6+zf_008*0.4" },
        { id: "narrator_calm_m", label: "沉稳男声", group: "narration", expr: "zm_010" },
        { id: "dialogue_gentle", label: "温柔少女", group: "dialogue", expr: "zf_003" },
        { id: "dialogue_cool", label: "清冷御姐", group: "dialogue", expr: "zf_004*0.65+zf_008*0.35" },
        { id: "dialogue_sweet", label: "软甜轻语", group: "dialogue", expr: "zf_003*0.7+zf_005*0.3" },
        { id: "dialogue_youth_m", label: "清朗少年", group: "dialogue", expr: "zm_009*0.6+zm_011*0.4" },
      ],
      voices: ["zf_001", "zf_002", "zf_003", "zf_004", "zf_005", "zf_008", "zm_009", "zm_010", "zm_011"],
    };
    try {
      const raw = await commandBus.getTheaterTtsVoices<Partial<TheaterTtsVoicesResponse> | null>();
      if (!raw || typeof raw !== "object" || !raw.providerId) {
        return fallback;
      }
      const rawIndex = raw.indexTts25;
      const normalizedIndex: TheaterIndexTts25Metadata | undefined =
        rawIndex && typeof rawIndex === "object"
          ? {
              providerId: rawIndex.providerId || "indextts25-native",
              ready: Boolean(rawIndex.ready),
              bundleDir: rawIndex.bundleDir ?? null,
              defaultRefAudioPath: rawIndex.defaultRefAudioPath ?? null,
              sampleRefAudios: Array.isArray(rawIndex.sampleRefAudios)
                ? rawIndex.sampleRefAudios
                : [],
              emotionLabels:
                Array.isArray(rawIndex.emotionLabels) && rawIndex.emotionLabels.length === 8
                  ? rawIndex.emotionLabels
                  : DEFAULT_INDEXTTS25_EMOTION_LABELS,
              emotionPresets:
                Array.isArray(rawIndex.emotionPresets) && rawIndex.emotionPresets.length > 0
                  ? rawIndex.emotionPresets
                  : DEFAULT_INDEXTTS25_EMOTION_PRESETS,
            }
          : undefined;
      return {
        ok: raw.ok ?? true,
        providerId: raw.providerId || fallback.providerId,
        ready: typeof raw.ready === "boolean" ? raw.ready : true,
        bundleDir: raw.bundleDir ?? null,
        error: raw.error ?? null,
        defaultNarratorVoice: raw.defaultNarratorVoice || fallback.defaultNarratorVoice,
        defaultDialogueVoice: raw.defaultDialogueVoice || fallback.defaultDialogueVoice,
        curatedPresets:
          Array.isArray(raw.curatedPresets) && raw.curatedPresets.length > 0
            ? raw.curatedPresets
            : fallback.curatedPresets,
        voices:
          Array.isArray(raw.voices) && raw.voices.length > 0 ? raw.voices : fallback.voices,
        indexTts25: normalizedIndex,
      };
    } catch {
      return fallback;
    }
  },
  rewind: (sessionId: string, keepTurns: number) =>
    commandBus
      .rewindTheaterSession<TheaterSession>(sessionId, keepTurns)
      .then(hydrateDerivedSessionTurns),
  getPresetStorage: (presetId: string) => commandBus.getTheaterPresetStorage(presetId),
  setPresetStorage: (presetId: string, entries: Record<string, string>) =>
    commandBus.setTheaterPresetStorage(presetId, entries),
  prepareTurn: (params: {
    sessionId: string;
    mode?: "normal" | "regenerate" | "continue";
    text?: string;
    parentNodeId?: string | null;
    nodeId?: string | null;
    guidedInstruction?: string | null;
    attachments?: string[];
    extraD0Injections?: string[];
  }) => commandBus.prepareTheaterTurn<TheaterPreparedTurnResponse>(params),
  finalizeTurn: (params: {
    pendingToken: string;
    processedText: string;
    storageMutations?: Record<string, string | null>;
    scriptMs?: number;
  }) =>
    (typeof params.scriptMs === "number" && Number.isFinite(params.scriptMs)
      ? dispatchProtocolPayload<TheaterSendTurnResponse>("runtime.elaina", "settings_write", {
          action: "theater_finalize_turn",
          pending_token: params.pendingToken,
          processed_text: params.processedText,
          ...(params.storageMutations && Object.keys(params.storageMutations).length > 0
            ? { storage_mutations: params.storageMutations }
            : {}),
          script_ms: Math.max(0, Math.round(params.scriptMs)),
        })
      : commandBus.finalizeTheaterTurn<TheaterSendTurnResponse>(params)
    ).then(hydrateSessionEnvelope),
  sendTurn: (
    sessionId: string,
    text: string,
    parentNodeId?: string | null,
    guidedInstruction?: string | null,
    opts?: TheaterPreparedRequestOverride & {
      attachments?: string[];
      extraD0Injections?: string[];
    },
  ) =>
    commandBus
      .sendTheaterTurn<TheaterSendTurnResponse>(
        sessionId,
        text,
        parentNodeId,
        guidedInstruction,
        opts
          ? {
              ...opts,
              preparedRequest: attachOverrideTelemetryToPreparedRequest(opts),
            }
          : undefined,
      )
      .then(hydrateSessionEnvelope),
  impersonate: (sessionId: string, hint?: string | null) =>
    commandBus.impersonateTheaterReply<{ draft: string }>(sessionId, hint),
  generateSparks: (
    sessionId: string,
    opts?: { nodeId?: string | null; styleHint?: string | null },
  ) =>
    commandBus
      .generateTheaterSparks<{
        sparks: string[];
        modelUsed: string;
        session: TheaterSession;
      }>(sessionId, opts)
      .then(hydrateSessionEnvelope),
  updateMemoryTables: (
    sessionId: string,
    opts: {
      tables?: TheaterMemoryTable[];
      enabled?: boolean;
      autoExtract?: boolean;
      updateMode?: TheaterMemoryTableUpdateMode;
      initDefault?: boolean;
      upgradeTemplate?: boolean;
    },
  ) =>
    commandBus
      .updateTheaterMemoryTables<TheaterSession>(sessionId, opts)
      .then(hydrateDerivedSessionTurns),
  saveSubscription: (subscription: TheaterAssetSubscription) =>
    commandBus.saveTheaterSubscription<TheaterAssetSubscription>(subscription),
  deleteSubscription: (subscriptionId: string) =>
    commandBus.deleteTheaterSubscription(subscriptionId),
  checkSubscriptions: (subscriptionId?: string) =>
    commandBus.checkTheaterSubscriptions<TheaterAssetUpdateCheckResult[]>(subscriptionId),
  discoverUpdateSources: async (): Promise<{ items: TheaterDiscoveredUpdateSource[] }> => {
    try {
      const res = await dispatchProtocolPayload<{ items?: TheaterDiscoveredUpdateSource[] }>(
        "runtime.elaina",
        "settings_write",
        { action: "theater_discover_update_sources" },
      );
      return { items: Array.isArray(res?.items) ? res.items : [] };
    } catch {
      const res = await dispatchProtocolPayload<{ items?: TheaterDiscoveredUpdateSource[] }>(
        "runtime.elaina",
        "settings_read",
        { scope: "theater_discover_update_sources" },
      );
      return { items: Array.isArray(res?.items) ? res.items : [] };
    }
  },
  applySubscription: (
    subscriptionId: string,
    opts?: { selectedKinds?: TheaterAssetKind[]; mergePolicy?: TheaterPresetMergePolicy },
  ) =>
    commandBus.applyTheaterSubscription<{
      subscription: TheaterAssetSubscription;
      appliedSummary: string[];
      backupIds: string[];
      snapshot: TheaterStateSnapshot;
    }>(subscriptionId, opts),
  listAssetBackups: (assetKind: TheaterAssetKind, targetId: string) =>
    commandBus.listTheaterAssetBackups<TheaterAssetBackupEntry[]>(assetKind, targetId),
  rollbackAsset: (assetKind: TheaterAssetKind, targetId: string, backupId: string) =>
    commandBus.rollbackTheaterAsset<{
      restoredVersion: string;
      backupId: string;
      snapshot: TheaterStateSnapshot;
    }>(assetKind, targetId, backupId),
  refreshMemoryTables: (sessionId: string) =>
    commandBus
      .refreshTheaterMemoryTables<{ session: TheaterSession; appliedOps: number }>(sessionId)
      .then(hydrateSessionEnvelope),
  updatePersonaAnalyzer: (payload: {
    sessionId: string;
    enabled?: boolean;
    config?: TheaterPersonaAnalyzerConfig;
    initDefault?: boolean;
    templateId?: string;
    importRubyJson?: string;
  }) =>
    commandBus
      .updateTheaterPersonaAnalyzer<{ ok: boolean; session: TheaterSession }>(payload)
      .then(hydrateSessionEnvelope),
  runPersonaAnalyzer: (payload: { sessionId: string; taskId?: string }) =>
    commandBus
      .runTheaterPersonaAnalyzer<{
        ok: boolean;
        session: TheaterSession;
        ranCount?: number;
        updatedEntries?: TheaterPersonaDossierEntry[];
      }>(payload)
      .then(hydrateSessionEnvelope),
  updatePersonaDossierEntry: (payload: {
    sessionId: string;
    entryId: string;
    title?: string;
    content?: string;
    group?: TheaterPersonaDossierGroup;
    enabled?: boolean;
    constant?: boolean;
    extraKeys?: string[];
    delete?: boolean;
  }) =>
    commandBus
      .updateTheaterPersonaDossierEntry<{ ok: boolean; session: TheaterSession }>(payload)
      .then(hydrateSessionEnvelope),
  getMindHistory: (params: {
    sessionId: string;
    leafId?: string;
    actorId?: string;
    directorMode?: boolean;
    cursor?: number;
    limit?: number;
  }) => commandBus.theaterGetMindHistory<TheaterMindHistoryPage>(params),
  reviewMindChange: (params: {
    sessionId: string;
    leafId?: string;
    actorId: string;
    expectedRevision: number;
    targetId: string;
    action: TheaterMindReviewAction;
    editedText?: string;
    reason?: string;
  }) => commandBus.theaterReviewMindChange<TheaterMindReviewResult>(params),
  updateUniversalStatus: async (payload: {
    sessionId: string;
    enabled?: boolean;
    theme?: TheaterUniversalTheme;
    updateMode?: TheaterUniversalStatusUpdateMode;
    providerOverride?: string | null;
    modelOverride?: string | null;
    injectD2Projection?: boolean;
    customMapImagePath?: string | null;
    perspectiveMode?: TheaterNarrativePerspectiveMode;
    stateOverride?: TheaterUniversalWorldState;
    nodeId?: string | null;
  }): Promise<{ ok: boolean; session: TheaterSession }> => {
    const raw = await commandBus.updateTheaterUniversalStatus<
      { ok?: boolean; session?: TheaterSession } | TheaterSession
    >(payload);
    if (raw && typeof raw === "object" && "session" in raw && raw.session) {
      return { ok: raw.ok ?? true, session: hydrateDerivedSessionTurns(raw.session) };
    }
    return { ok: true, session: hydrateDerivedSessionTurns(raw as TheaterSession) };
  },
  runUniversalStatus: async (payload: {
    sessionId: string;
    nodeId?: string | null;
  }): Promise<{
    ok: boolean;
    session?: TheaterSession;
    worldState?: TheaterUniversalWorldState | null;
    error?: string | null;
  }> => {
    const raw = await commandBus.runTheaterUniversalStatus<{
      ok?: boolean;
      session?: TheaterSession;
      worldState?: TheaterUniversalWorldState | null;
      state?: TheaterUniversalWorldState | null;
      error?: string | null;
    }>(payload);
    return {
      ok: raw?.ok ?? true,
      session: raw?.session ? hydrateDerivedSessionTurns(raw.session) : undefined,
      worldState: raw?.worldState ?? raw?.state ?? null,
      error: raw?.error ?? null,
    };
  },
  getSyncStatus: () => commandBus.getTheaterSyncStatus<TheaterSyncStatusResponse>(),
  updateSyncConfig: (patch: {
    lanEnabled?: boolean;
    lanPort?: number;
    lanUrl?: string;
    lanToken?: string;
    regenerateToken?: boolean;
    webdavEnabled?: boolean;
    webdavUrl?: string;
    webdavUsername?: string;
    webdavPassword?: string;
    syncApiKeys?: boolean;
    autoSyncOnFinish?: boolean;
  }) => commandBus.updateTheaterSyncConfig<TheaterSyncStatusResponse>(patch),
  syncNow: (payload: {
    target: "lan" | "webdav";
    lanUrl?: string;
    pairingToken?: string;
    includeAvatars?: boolean;
    includeApiKeys?: boolean;
  }) => commandBus.runTheaterSyncNow<TheaterSyncReport>(payload),
  saveCard: (card: TheaterCharacterCard, avatarBase64?: string | null) =>
    commandBus.saveTheaterCard<TheaterCharacterCard>(card, avatarBase64),
  duplicateCard: (cardId: string, newName?: string | null) =>
    commandBus.duplicateTheaterCard<TheaterCharacterCard>(cardId, newName),
  lintCard: (card: TheaterCharacterCard) =>
    commandBus.lintTheaterCard<TheaterCardLintReport>(card),
  exportCard: (card: TheaterCharacterCard, format: "png" | "json_v3" | "json_v2") =>
    commandBus.exportTheaterCard<TheaterCardExportResult>(card, format),
  copilotChat: (params: {
    card: TheaterCharacterCard;
    history: Array<{ role: "user" | "assistant"; content: string }>;
    message: string;
    materialExcerpt?: string | null;
    providerOverride?: string | null;
    modelOverride?: string | null;
  }) => commandBus.chatTheaterCardCopilot<TheaterCardCopilotResponse>(params),
  generateCardCover: (cardId: string, prompt: string) =>
    commandBus.generateTheaterCardCover<{ card: TheaterCharacterCard; avatarPath: string }>(
      cardId,
      prompt,
    ),
  exportCardWorkspace: (card: TheaterCharacterCard, directory: string) =>
    commandBus.exportTheaterCardWorkspace<TheaterCardWorkspaceSyncReport>(card, directory),
  importCardWorkspace: (directory: string, cardId?: string | null) =>
    commandBus.importTheaterCardWorkspace<TheaterCharacterCard>(directory, cardId),
  editNode: (
    sessionId: string,
    nodeId: string,
    opts: { userInput?: string; displayText?: string; greetingIndex?: number },
  ) =>
    commandBus
      .editTheaterNode<TheaterSession>(sessionId, nodeId, opts)
      .then(hydrateDerivedSessionTurns),
  selectNode: (sessionId: string, nodeId: string, followLatestDescendant = true) =>
    commandBus
      .selectTheaterNode<TheaterSession>(sessionId, nodeId, followLatestDescendant)
      .then(hydrateDerivedSessionTurns),
  deleteNode: (sessionId: string, nodeId: string, mode: "prune" | "single" = "prune") =>
    commandBus
      .deleteTheaterNode<TheaterSession>(sessionId, nodeId, mode)
      .then(hydrateDerivedSessionTurns),
  forkSession: (sessionId: string, nodeId: string, title?: string | null) =>
    commandBus
      .forkTheaterSession<TheaterSession>(sessionId, nodeId, title)
      .then(hydrateDerivedSessionTurns),
  exportSessionJsonl: (sessionId: string) =>
    commandBus.exportTheaterSessionJsonl<TheaterExportJsonlResult>(sessionId),
  importSessionJsonl: (cardId: string, jsonlContent: string, title?: string | null) =>
    commandBus
      .importTheaterSessionJsonl<TheaterSession>(cardId, jsonlContent, title)
      .then(hydrateDerivedSessionTurns),
  exportSessionLightNovel: (sessionId: string, format: "markdown" | "html" = "markdown") =>
    commandBus.exportTheaterSessionLightNovel<TheaterExportLightNovelResult>(sessionId, format),
  updateSessionCast: (
    sessionId: string,
    payload: { guestCardIds?: string[]; speakerVoiceMap?: Record<string, string> },
  ) =>
    commandBus
      .updateTheaterSessionCast<TheaterSession>(sessionId, payload)
      .then(hydrateDerivedSessionTurns),
  regenerateNode: (
    sessionId: string,
    nodeId: string,
    opts?: TheaterPreparedRequestOverride & {
      guidedInstruction?: string | null;
    },
  ) =>
    commandBus
      .regenerateTheaterNode<TheaterSendTurnResponse>(
        sessionId,
        nodeId,
        opts
          ? {
              ...opts,
              preparedRequest: attachOverrideTelemetryToPreparedRequest(opts),
            }
          : undefined,
      )
      .then(hydrateSessionEnvelope),
  continueNode: (
    sessionId: string,
    nodeId: string,
    opts?: TheaterPreparedRequestOverride & {
      guidedInstruction?: string | null;
    },
  ) =>
    commandBus
      .continueTheaterNode<TheaterSendTurnResponse>(
        sessionId,
        nodeId,
        opts
          ? {
              ...opts,
              preparedRequest: attachOverrideTelemetryToPreparedRequest(opts),
            }
          : undefined,
      )
      .then(hydrateSessionEnvelope),
  cancelTurn: (sessionId: string) =>
    commandBus.cancelTheaterTurn(sessionId),
  updateStatData: (
    sessionId: string,
    statData: Record<string, unknown>,
    opts?: { nodeId?: string | null; merge?: boolean },
  ) =>
    commandBus
      .updateTheaterStatData<TheaterSession>(sessionId, statData, opts)
      .then(hydrateDerivedSessionTurns),
  flushCatalog: () => commandBus.flushTheaterCatalog(),
  bridgeVariablesBatch: (sessionId: string, ops: Array<Record<string, unknown>>) =>
    commandBus
      .theaterBridgeVariablesBatch<{
        session: TheaterSession;
        globalVars: Record<string, string>;
        charVars: Record<string, string>;
        activeStatData: Record<string, unknown>;
        mutated: boolean;
        results: unknown[];
      }>(sessionId, ops)
      .then(hydrateSessionEnvelope),
  bridgeMessagesBatch: (sessionId: string, ops: Array<Record<string, unknown>>) =>
    commandBus
      .theaterBridgeMessagesBatch<{
        session: TheaterSession;
        messages: unknown[];
        lastMessageId: number;
        mutated: boolean;
        results: unknown[];
      }>(sessionId, ops)
      .then(hydrateSessionEnvelope),
  bridgeLorebookBatch: (sessionId: string, ops: Array<Record<string, unknown>>) =>
    commandBus
      .theaterBridgeLorebookBatch<{
        worldbooks: TheaterWorldbook[];
        cardLorebook: TheaterLorebookEntry[];
        session: TheaterSession;
        mutated: boolean;
        results: unknown[];
      }>(sessionId, ops)
      .then(hydrateSessionEnvelope),
  bridgeGenerateRaw: (sessionId: string, options: Record<string, unknown>) =>
    commandBus.theaterBridgeGenerateRaw<{
      text: string;
      model?: string;
    }>(sessionId, options),
  bridgeUpdatePreset: (
    sessionId: string,
    presetName: string | undefined,
    preset: Record<string, unknown>,
  ) =>
    commandBus.theaterBridgeUpdatePreset<{
      ok: boolean;
      mutated: boolean;
      preset: TheaterPreset;
    }>(sessionId, presetName, preset),
  bridgeUpdateRegexes: (
    sessionId: string,
    regexes: Array<Record<string, unknown>>,
  ) =>
    commandBus.theaterBridgeUpdateRegexes<{
      ok: boolean;
      mutated: boolean;
      card?: TheaterCharacterCard | null;
      preset?: TheaterPreset | null;
      globalRegexScripts?: TheaterRegexScript[];
    }>(sessionId, regexes),
  executeSlash: (sessionId: string, command: string, executeGeneration = false) =>
    commandBus
      .executeTheaterSlash<TheaterSlashExecuteResponse>(
        sessionId,
        command,
        executeGeneration,
      )
      .then(hydrateSlashResponse),
  draftCgPrompt: (
    sessionId: string,
    turnId: string,
    opts?: {
      promptTemplate?: string;
      stylePrefix?: string;
      customDistillPrompt?: string;
    },
  ) => commandBus.draftTheaterCgPrompt<TheaterDraftCgPromptResponse>(sessionId, turnId, opts),
  generateCg: (sessionId: string, turnId: string, opts?: TheaterGenerateCgOptions) =>
    commandBus.generateTheaterCg<TheaterGenerateCgResponse>(sessionId, turnId, opts),
  listComfyWorkflows: () =>
    commandBus.listTheaterComfyWorkflows<{ workflows: ComfyWorkflowSummary[] }>(),
  importComfyWorkflow: (payload: {
    name: string;
    description?: string;
    rawJson?: string;
    starterTemplate?: "anima3";
    workflowId?: string;
    autoMap?: boolean;
  }) =>
    commandBus.importTheaterComfyWorkflow<{
      workflow: ComfyWorkflowSummary;
      autoMapSummary: ComfyAutoMapSummary;
    }>(payload),
  deleteComfyWorkflow: (workflowId: string) =>
    commandBus.deleteTheaterComfyWorkflow<{ deleted: boolean }>(workflowId),
  probeComfyUi: (payload: { provider?: string; baseUrl?: string }) =>
    commandBus.probeTheaterComfyUi<ComfyProbeResult>(payload),
  listChatu8Presets: () =>
    commandBus.listTheaterChatu8Presets<{ presets: Chatu8PresetSummary[] }>(),
  importChatu8Preset: (payload: { rawJson: string; name?: string; presetId?: string }) =>
    commandBus.importTheaterChatu8Preset<{ preset: Chatu8PresetSummary }>(payload),
  deleteChatu8Preset: (presetId: string) =>
    commandBus.deleteTheaterChatu8Preset<{ deleted: boolean }>(presetId),
  planInlineIllustrations: (
    sessionId: string,
    turnId: string,
    opts?: { presetId?: string; imageCount?: number; userRequirement?: string },
  ) =>
    commandBus
      .planTheaterInlineIllustrations<{
        session: TheaterSession;
        illustrations: TheaterInlineIllustration[];
        activeEntries: number;
        triggeredEntries: number;
      }>(sessionId, turnId, opts)
      .then(hydrateSessionEnvelope),
  renderInlineIllustration: (
    sessionId: string,
    turnId: string,
    illustrationId: string,
    opts?: TheaterGenerateCgOptions,
  ) =>
    commandBus
      .renderTheaterInlineIllustration<{
        session: TheaterSession;
        illustration?: TheaterInlineIllustration;
        rendered?: number;
        failed?: number;
      }>(sessionId, turnId, illustrationId, opts)
      .then(hydrateSessionEnvelope),
  deleteInlineIllustration: (sessionId: string, turnId: string, illustrationId: string) =>
    commandBus
      .deleteTheaterInlineIllustration<TheaterSession>(sessionId, turnId, illustrationId)
      .then(hydrateDerivedSessionTurns),
  extractVisualDna: (sessionId: string) =>
    commandBus
      .extractTheaterVisualDna<{
        visualDnaMap: Record<string, string>;
        extractedCount: number;
        model?: string;
        session: TheaterSession;
      }>(sessionId)
      .then(hydrateSessionEnvelope),
  getColabState: () =>
    commandBus.getTheaterColabState<{
      config: ColabComfyConfig;
      status: ColabComfyStatusSnapshot;
    }>(),
  saveColabConfig: (
    config: ColabComfyConfig,
    opts?: { clearHfToken?: boolean },
  ) =>
    commandBus.saveTheaterColabConfig<{
      config: ColabComfyConfig;
      status: ColabComfyStatusSnapshot;
    }>(config as unknown as Record<string, unknown>, opts),
  refreshColabAccounts: () =>
    commandBus.refreshTheaterColabAccounts<{
      accountUsages: ColabAccountUsage[];
      status: ColabComfyStatusSnapshot;
    }>(),
  startColabGrab: () =>
    commandBus.startTheaterColabGrab<{ status: ColabComfyStatusSnapshot }>(),
  cancelColabGrab: () =>
    commandBus.cancelTheaterColabGrab<{ status: ColabComfyStatusSnapshot }>(),
  attachColabSession: (payload: {
    command: string;
    account?: string;
    sessionName: string;
    gpu?: string;
  }) => commandBus.attachTheaterColabSession<{ status: ColabComfyStatusSnapshot }>(payload),
  stopColab: (opts?: { stopRemoteVm?: boolean; command?: string; sessionName?: string }) =>
    commandBus.stopTheaterColab<{ status: ColabComfyStatusSnapshot }>(opts),
  listCardGalleryFiles: (cardId: string) =>
    commandBus.listTheaterCardGalleryFiles<TheaterCardGalleryScan>(cardId),
  setCardGalleryDir: (cardId: string, dirPath: string | null) =>
    commandBus.setTheaterCardGalleryDir<TheaterCardGalleryScan>(cardId, dirPath),
  openCardGalleryDir: (cardId: string) =>
    commandBus.openTheaterCardGalleryDir<{ directory: string }>(cardId),
  downloadCardGalleryImages: (cardId: string, urls: string[]) =>
    commandBus.downloadTheaterCardGalleryImages<TheaterGalleryDownloadReport>(cardId, urls),
};

export async function fileToBase64(file: File): Promise<string> {
  const buffer = await file.arrayBuffer();
  const bytes = new Uint8Array(buffer);
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}
