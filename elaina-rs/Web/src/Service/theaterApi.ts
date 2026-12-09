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
export type TheaterRoleMergeStrategy = "native" | "merge_consecutive" | "strict_alternating";
export type TheaterPrefillMode = "disabled" | "assistant_message" | "fallback_user_hint";
export type TheaterRegexPlacement = "user_input" | "ai_output" | "prompt_only";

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
  prompts: TheaterPromptBlock[];
  regexScripts: TheaterRegexScript[];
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
  historyTurnsIncluded: number;
  lorebookHits: TheaterLorebookHitTrace[];
  appliedRegexNames: string[];
  warnings: string[];
  messages: TheaterPromptTraceMessage[];
}

export interface TheaterCharacterCard {
  id: string;
  name: string;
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
  regexScripts?: TheaterRegexScript[];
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
  memoryScope: TheaterMemoryScope;
  flowbackOptIn: boolean;
  presetId?: string | null;
  personaId?: string | null;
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
  createdAt: string;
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
  authorNote?: string;
  authorNoteDepth?: number;
  authorNoteRole?: TheaterPromptRole;
  storySummary?: string;
  chronicles?: TheaterChronicleEntry[];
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
  activeAudioSurface?: string | null;
}

export interface TheaterSendTurnResponse {
  session: TheaterSession;
  latestTurn: TheaterTurn;
  sceneStatus?: string | null;
  loreMatched: number;
  promptTrace?: TheaterPromptAssemblyTrace | null;
  streamWarning?: string | null;
  metrics?: TheaterTurnMetrics | null;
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

export function isTheaterNarratorSpeaker(speakerId?: string | null): boolean {
  const trimmed = (speakerId ?? "").trim().toLowerCase();
  return trimmed === "旁白" || trimmed === "narrator" || trimmed === "system";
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
  acquireAudioLease: () => commandBus.manageTheaterAudioLease("acquire"),
  releaseAudioLease: (token: number) => commandBus.manageTheaterAudioLease("release", token),
  rewind: (sessionId: string, keepTurns: number) =>
    commandBus.rewindTheaterSession<TheaterSession>(sessionId, keepTurns),
  sendTurn: (sessionId: string, text: string, parentNodeId?: string | null) =>
    commandBus.sendTheaterTurn<TheaterSendTurnResponse>(sessionId, text, parentNodeId),
  editNode: (
    sessionId: string,
    nodeId: string,
    opts: { userInput?: string; displayText?: string },
  ) => commandBus.editTheaterNode<TheaterSession>(sessionId, nodeId, opts),
  selectNode: (sessionId: string, nodeId: string, followLatestDescendant = true) =>
    commandBus.selectTheaterNode<TheaterSession>(sessionId, nodeId, followLatestDescendant),
  deleteNode: (sessionId: string, nodeId: string) =>
    commandBus.deleteTheaterNode<TheaterSession>(sessionId, nodeId),
  regenerateNode: (sessionId: string, nodeId: string) =>
    commandBus.regenerateTheaterNode<TheaterSendTurnResponse>(sessionId, nodeId),
  continueNode: (sessionId: string, nodeId: string) =>
    commandBus.continueTheaterNode<TheaterSendTurnResponse>(sessionId, nodeId),
  draftCgPrompt: (sessionId: string, turnId: string) =>
    commandBus.draftTheaterCgPrompt<TheaterDraftCgPromptResponse>(sessionId, turnId),
  generateCg: (sessionId: string, turnId: string, opts?: TheaterGenerateCgOptions) =>
    commandBus.generateTheaterCg<TheaterGenerateCgResponse>(sessionId, turnId, opts),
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
