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
  lorebook: Array<{ id: string; keys: string[]; content: string }>;
}

export interface TheaterTurn {
  id: string;
  role: "user" | "stage";
  userInput?: string | null;
  beats: TheaterStageBeat[];
  suggestedActions: string[];
  backgroundPath?: string | null;
  cgPath?: string | null;
  createdAt: string;
}

export interface TheaterSessionSummary {
  id: string;
  title: string;
  cardId: string;
  memoryScope: TheaterMemoryScope;
  flowbackOptIn: boolean;
  turnCount: number;
  currentSceneTag?: string | null;
  currentBackgroundPath?: string | null;
  updatedAt: string;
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
  updatedAt: string;
}

export interface TheaterStateSnapshot {
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  activeAudioSurface?: string | null;
}

export interface TheaterSendTurnResponse {
  session: TheaterSession;
  latestTurn: TheaterTurn;
  sceneStatus?: string | null;
  loreMatched: number;
  memoryWriteTarget: "companion_shared" | "theater_isolated";
}

export interface TheaterGenerateCgResponse {
  status: "cache_hit" | "generated" | "unconfigured";
  imagePath?: string | null;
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
    opts: { memoryScope?: TheaterMemoryScope; flowbackOptIn?: boolean },
  ) => commandBus.updateTheaterSettings<TheaterSession>(sessionId, opts),
  updateCardVoice: (cardId: string, voiceBinding: TheaterVoiceBinding | null) =>
    commandBus.updateTheaterCardVoice<TheaterCharacterCard>(cardId, voiceBinding),
  acquireAudioLease: () => commandBus.manageTheaterAudioLease("acquire"),
  releaseAudioLease: (token: number) => commandBus.manageTheaterAudioLease("release", token),
  rewind: (sessionId: string, keepTurns: number) =>
    commandBus.rewindTheaterSession<TheaterSession>(sessionId, keepTurns),
  sendTurn: (sessionId: string, text: string) =>
    commandBus.sendTheaterTurn<TheaterSendTurnResponse>(sessionId, text),
  generateCg: (sessionId: string, turnId: string) =>
    commandBus.generateTheaterCg<TheaterGenerateCgResponse>(sessionId, turnId),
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
