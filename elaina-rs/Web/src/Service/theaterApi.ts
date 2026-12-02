import { commandBus } from "./commandBus";

export type TheaterMemoryScope = "isolated" | "companion_shared";
export type TheaterCameraCue = "center" | "focus_speaker" | "close_up" | "wide" | "shake";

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
  tags: string[];
  visualKind: "layered_rig" | "portrait_sprites" | "card_avatar";
  avatarPath?: string | null;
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

export const theaterApi = {
  getState: () => commandBus.getTheaterState<TheaterStateSnapshot>(),
  getSession: (id: string) => commandBus.getTheaterSession<TheaterSession>(id),
  importCard: (contentBase64: string) =>
    commandBus.importTheaterCard<TheaterCharacterCard>(contentBase64),
  deleteCard: (cardId: string) => commandBus.deleteTheaterCard(cardId),
  createSession: (cardId: string, title?: string) =>
    commandBus.createTheaterSession<TheaterSession>(cardId, title),
  deleteSession: (sessionId: string) => commandBus.deleteTheaterSession(sessionId),
  updateSettings: (
    sessionId: string,
    opts: { memoryScope?: TheaterMemoryScope; flowbackOptIn?: boolean },
  ) => commandBus.updateTheaterSettings<TheaterSession>(sessionId, opts),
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
