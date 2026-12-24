import { commandBus } from "./commandBus";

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
export type TheaterLorebookPosition = "before_char" | "after_char" | "at_depth";
export type TheaterInjectionPosition = "relative" | "in_chat";
export type TheaterOutputProtocolMode = "direct_narrative" | "director_ndjson";
export type TheaterRoleMergeStrategy =
  | "native"
  | "merge_consecutive"
  | "strict_alternating"
  | "single_user";
export type TheaterPrefillMode = "disabled" | "assistant_message" | "fallback_user_hint";
export type TheaterRegexPlacement = "user_input" | "ai_output" | "prompt_only";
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
}

export interface TheaterSamplingParams {
  temperature?: number | null;
  topP?: number | null;
  topK?: number | null;
  frequencyPenalty?: number | null;
  presencePenalty?: number | null;
  maxTokens?: number | null;
  contextBudgetChars: number;
  stop: string[];
  thinkingMode?: string | null;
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

export interface TheaterPreset {
  id: string;
  name: string;
  description: string;
  builtin: boolean;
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
  updatedAt: string;
}

export interface TheaterWorldbook {
  id: string;
  name: string;
  description: string;
  enabledGlobally: boolean;
  useSemantic: boolean;
  scanDepth: number;
  maxEntries: number;
  maxChars: number;
  entries: TheaterLorebookEntry[];
  updatedAt: string;
}

export interface TheaterLorebookHitTrace {
  worldbookName: string;
  entryId: string;
  entryName: string;
  position: TheaterLorebookPosition;
  depth: number;
  reason: string;
  score: number;
  chars: number;
}

export interface TheaterPromptTraceMessage {
  role: string;
  source: string;
  content: string;
}

export interface TheaterPromptAssemblyTrace {
  presetId: string;
  presetName: string;
  outputMode: TheaterOutputProtocolMode;
  totalChars: number;
  estimatedTokens?: number;
  contextBudgetTokens?: number;
  historyTurnsIncluded: number;
  lorebookHits: TheaterLorebookHitTrace[];
  appliedRegexNames: string[];
  warnings: string[];
  messages: TheaterPromptTraceMessage[];
}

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
}

export interface TheaterTurnMetrics {
  provider: string;
  model: string;
  promptTokens: number;
  completionTokens: number;
  cachedTokens: number;
  totalTokens: number;
  cacheHitRatio: number;
  ttftMs: number;
  totalMs: number;
  tps: number;
  estimatedCostUsd?: number | null;
  usageEstimated: boolean;
}

export interface TheaterTurn {
  id: string;
  role: "user" | "stage";
  userInput?: string | null;
  beats: TheaterStageBeat[];
  suggestedActions: string[];
  backgroundPath?: string | null;
  cgPath?: string | null;
  thinkingText?: string | null;
  metrics?: TheaterTurnMetrics | null;
  statData?: Record<string, unknown> | null;
  rawOutput?: string | null;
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
  updatedAt: string;
}

export interface TheaterStoryNode {
  id: string;
  parentId?: string | null;
  userInput?: string | null;
  stageTurn: TheaterTurn;
  statData?: Record<string, unknown> | null;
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

export interface TheaterDrawingConfig {
  provider?: string | null;
  model?: string | null;
  size?: string | null;
  quality?: string | null;
  stylePrefix: string;
  distillPromptWithLlm: boolean;
  useCardReference: boolean;
  autoBackdrop: boolean;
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
  compaction?: TheaterCompactionSettings;
  streamOutput?: boolean;
  drawing?: TheaterDrawingConfig;
  providerOverride?: string | null;
  modelOverride?: string | null;
  worldbookIds?: string[];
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
  cardRenderModePrefs?: Record<string, TheaterRenderMode>;
  injectTypographyGuide?: boolean;
  subscriptions?: TheaterAssetSubscription[];
  activeAudioSurface?: string | null;
}

export interface TheaterPreparedTurnResponse {
  prepareToken?: string;
  presetId: string;
  presetName: string;
  spresetEnabled: boolean;
  spreset?: TheaterSPresetConfig | null;
  storage: Record<string, string>;
  request: Record<string, unknown>;
  trace: TheaterPromptAssemblyTrace;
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

export interface TheaterDraftCgPromptResponse {
  prompt: string;
  usedLlm: boolean;
  effectiveProvider?: string | null;
  effectiveModel?: string | null;
  effectiveApiType?: string | null;
  hasCardReference: boolean;
  isElainaCard: boolean;
}

export interface TheaterGenerateCgOptions {
  prompt?: string;
  force?: boolean;
  size?: string;
  quality?: string;
  provider?: string | null;
  model?: string | null;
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
  return false;
}

/**
 * Deterministic `Auto` detector for card-authored HTML/CSS/JS frontends.
 * Plain-text cards, MVU-only cards, and presets with simple `<details>`/`<div>` prose badges
 * resolve to `false` (Grimoire), while light- and heavy-frontend cards resolve to `true`.
 */
export function detectCardHasTavernFrontend(params: {
  card?: Pick<TheaterCharacterCard, "firstMes" | "alternateGreetings" | "regexScripts"> | null;
  turnRawOutput?: string | null;
  turnDisplayText?: string | null;
}): boolean {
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

export const theaterApi = {
  getState: () => commandBus.getTheaterState<TheaterStateSnapshot>(),
  getSession: (id: string) => commandBus.getTheaterSession<TheaterSession>(id),
  importCard: (contentBase64: string) =>
    commandBus.importTheaterCard<TheaterCharacterCard>(contentBase64),
  deleteCard: (cardId: string) => commandBus.deleteTheaterCard(cardId),
  createSession: (cardId: string, title?: string, greetingIndex?: number) =>
    commandBus.createTheaterSession<TheaterSession>(cardId, title, greetingIndex),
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
      title?: string;
    },
  ) => commandBus.updateTheaterSettings<TheaterSession>(sessionId, opts),
  savePersona: (persona: TheaterUserPersona) =>
    commandBus.saveTheaterPersona<TheaterUserPersona>(persona),
  deletePersona: (personaId: string) => commandBus.deleteTheaterPersona(personaId),
  setDefaultPersona: (personaId: string) => commandBus.setDefaultTheaterPersona(personaId),
  summarizeSession: (sessionId: string) =>
    commandBus.summarizeTheaterSession<{ session: TheaterSession; summary: string }>(sessionId),
  archiveBatch: (sessionId: string, opts?: { batchSize?: number; keepRecent?: number }) =>
    commandBus.archiveTheaterBatch<{ session: TheaterSession; entry: TheaterChronicleEntry }>(
      sessionId,
      opts,
    ),
  consolidateChronicles: (sessionId: string) =>
    commandBus.consolidateTheaterChronicles<{
      session: TheaterSession;
      entry: TheaterChronicleEntry;
      replacedCount: number;
    }>(sessionId),
  updateChronicle: (
    sessionId: string,
    chronicleId: string,
    opts: { title?: string; content?: string; hideCoveredTurns?: boolean; enabled?: boolean },
  ) => commandBus.updateTheaterChronicle<TheaterSession>(sessionId, chronicleId, opts),
  deleteChronicle: (sessionId: string, chronicleId: string) =>
    commandBus.deleteTheaterChronicle<TheaterSession>(sessionId, chronicleId),
  promoteChronicleToWorldbook: (
    sessionId: string,
    chronicleId: string,
    opts?: { entryName?: string; keys?: string[] },
  ) =>
    commandBus.promoteTheaterChronicleToWorldbook<{
      session: TheaterSession;
      worldbook: TheaterWorldbook;
      entry: TheaterLorebookEntry;
    }>(sessionId, chronicleId, opts),
  savePreset: (preset: TheaterPreset) => commandBus.saveTheaterPreset<TheaterPreset>(preset),
  deletePreset: (presetId: string) => commandBus.deleteTheaterPreset(presetId),
  setActivePreset: (presetId: string) => commandBus.setActiveTheaterPreset(presetId),
  importPreset: (contentJson: string, name?: string) =>
    commandBus.importTheaterPreset<TheaterPreset>(contentJson, name),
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
  setTypographyGuide: (enabled: boolean) =>
    commandBus.setTheaterTypographyGuide<{ injectTypographyGuide: boolean }>(enabled),
  acquireAudioLease: () => commandBus.manageTheaterAudioLease("acquire"),
  releaseAudioLease: (token: number) => commandBus.manageTheaterAudioLease("release", token),
  rewind: (sessionId: string, keepTurns: number) =>
    commandBus.rewindTheaterSession<TheaterSession>(sessionId, keepTurns),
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
  }) => commandBus.prepareTheaterTurn<TheaterPreparedTurnResponse>(params),
  finalizeTurn: (params: {
    pendingToken: string;
    processedText: string;
    storageMutations?: Record<string, string | null>;
  }) => commandBus.finalizeTheaterTurn<TheaterSendTurnResponse>(params),
  sendTurn: (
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
    },
  ) =>
    commandBus.sendTheaterTurn<TheaterSendTurnResponse>(
      sessionId,
      text,
      parentNodeId,
      guidedInstruction,
      opts,
    ),
  impersonate: (sessionId: string, hint?: string | null) =>
    commandBus.impersonateTheaterReply<{ draft: string }>(sessionId, hint),
  generateSparks: (
    sessionId: string,
    opts?: { nodeId?: string | null; styleHint?: string | null },
  ) =>
    commandBus.generateTheaterSparks<{
      sparks: string[];
      modelUsed: string;
      session: TheaterSession;
    }>(sessionId, opts),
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
  ) => commandBus.updateTheaterMemoryTables<TheaterSession>(sessionId, opts),
  saveSubscription: (subscription: TheaterAssetSubscription) =>
    commandBus.saveTheaterSubscription<TheaterAssetSubscription>(subscription),
  deleteSubscription: (subscriptionId: string) =>
    commandBus.deleteTheaterSubscription(subscriptionId),
  checkSubscriptions: (subscriptionId?: string) =>
    commandBus.checkTheaterSubscriptions<TheaterAssetUpdateCheckResult[]>(subscriptionId),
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
    commandBus.refreshTheaterMemoryTables<{ session: TheaterSession; appliedOps: number }>(
      sessionId,
    ),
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
  ) => commandBus.editTheaterNode<TheaterSession>(sessionId, nodeId, opts),
  selectNode: (sessionId: string, nodeId: string, followLatestDescendant = true) =>
    commandBus.selectTheaterNode<TheaterSession>(sessionId, nodeId, followLatestDescendant),
  deleteNode: (sessionId: string, nodeId: string, mode: "prune" | "single" = "prune") =>
    commandBus.deleteTheaterNode<TheaterSession>(sessionId, nodeId, mode),
  regenerateNode: (
    sessionId: string,
    nodeId: string,
    opts?: {
      preparedRequest?: Record<string, unknown> | null;
      storageMutations?: Record<string, string | null>;
      chatMetadata?: Record<string, unknown>;
      deferOutputPreprocess?: boolean;
      prepareToken?: string;
    },
  ) => commandBus.regenerateTheaterNode<TheaterSendTurnResponse>(sessionId, nodeId, opts),
  continueNode: (
    sessionId: string,
    nodeId: string,
    opts?: {
      preparedRequest?: Record<string, unknown> | null;
      storageMutations?: Record<string, string | null>;
      chatMetadata?: Record<string, unknown>;
      deferOutputPreprocess?: boolean;
      prepareToken?: string;
    },
  ) => commandBus.continueTheaterNode<TheaterSendTurnResponse>(sessionId, nodeId, opts),
  cancelTurn: (sessionId: string) =>
    commandBus.cancelTheaterTurn(sessionId),
  updateStatData: (
    sessionId: string,
    statData: Record<string, unknown>,
    opts?: { nodeId?: string | null; merge?: boolean },
  ) => commandBus.updateTheaterStatData<TheaterSession>(sessionId, statData, opts),
  flushCatalog: () => commandBus.flushTheaterCatalog(),
  bridgeVariablesBatch: (sessionId: string, ops: Array<Record<string, unknown>>) =>
    commandBus.theaterBridgeVariablesBatch<{
      session: TheaterSession;
      globalVars: Record<string, string>;
      charVars: Record<string, string>;
      activeStatData: Record<string, unknown>;
      mutated: boolean;
      results: unknown[];
    }>(sessionId, ops),
  bridgeMessagesBatch: (sessionId: string, ops: Array<Record<string, unknown>>) =>
    commandBus.theaterBridgeMessagesBatch<{
      session: TheaterSession;
      messages: unknown[];
      lastMessageId: number;
      mutated: boolean;
      results: unknown[];
    }>(sessionId, ops),
  bridgeLorebookBatch: (sessionId: string, ops: Array<Record<string, unknown>>) =>
    commandBus.theaterBridgeLorebookBatch<{
      worldbooks: TheaterWorldbook[];
      cardLorebook: TheaterLorebookEntry[];
      session: TheaterSession;
      mutated: boolean;
      results: unknown[];
    }>(sessionId, ops),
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
    commandBus.executeTheaterSlash<{
      pipeOutput: string;
      echoes: string[];
      setInput?: string | null;
      queuedSends: string[];
      triggerRequested: boolean;
      variablesMutated: boolean;
      messagesMutated: boolean;
      unsupportedCommands: string[];
      session: TheaterSession;
      turnResponse?: TheaterSendTurnResponse | null;
    }>(sessionId, command, executeGeneration),
  draftCgPrompt: (sessionId: string, turnId: string) =>
    commandBus.draftTheaterCgPrompt<TheaterDraftCgPromptResponse>(sessionId, turnId),
  generateCg: (sessionId: string, turnId: string, opts?: TheaterGenerateCgOptions) =>
    commandBus.generateTheaterCg<TheaterGenerateCgResponse>(sessionId, turnId, opts),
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
