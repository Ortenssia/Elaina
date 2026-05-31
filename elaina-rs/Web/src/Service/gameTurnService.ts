import { type CharacterCard } from "../dialogues/agents";
import { type GameMode, type TRPGState } from "../dialogues/games";
import { determineFreeChatRepliers } from "../dialogues/freeChatRules";
import { synthesizeSystemPrompt } from "../dialogues/roleplayEngine";
import { type DialogueMessage } from "./gameService";

export interface AgentTurnRuntime {
  characterPool: Record<string, CharacterCard>;
  getNamesMap: () => Record<string, string>;
  fetchAgentResponse: (
    agentId: string,
    customSystemPrompt: string,
    history: DialogueMessage[]
  ) => Promise<string>;
  cleanAgentReply: (rawText: string) => string;
  publishMessages: (messages: DialogueMessage[]) => void;
  scrollToBottom: () => void;
  onElainaReply: (rawText: string) => void;
}

export interface FreeChatTurnOptions extends AgentTurnRuntime {
  userText: string;
  activeAgents: string[];
  initialMessages: DialogueMessage[];
}

export interface TrpgTurnOptions extends AgentTurnRuntime {
  activeAgents: string[];
  initialMessages: DialogueMessage[];
  trpgState: TRPGState;
  gmPromptSuffix?: string;
  applyGmStateChange: (rawText: string) => string;
}

export async function runFreeChatTurn(options: FreeChatTurnOptions): Promise<DialogueMessage[]> {
  const repliers = determineFreeChatRepliers(
    options.userText,
    options.activeAgents,
    options.characterPool
  );

  return runAgentReplySequence({
    ...options,
    agentIds: repliers,
    gameMode: "free_chat",
    gameState: null,
    messages: options.initialMessages,
    delayMs: 800,
  });
}

export async function runTrpgTurn(options: TrpgTurnOptions): Promise<DialogueMessage[]> {
  const gmPreset = options.characterPool.gm;
  const gmPrompt =
    synthesizeSystemPrompt(gmPreset, "trpg", options.trpgState, "gm", options.getNamesMap()) +
    (options.gmPromptSuffix ?? "");
  const gmReply = await options.fetchAgentResponse("gm", gmPrompt, options.initialMessages);
  const cleanGmReply = options.applyGmStateChange(gmReply);

  const gmMsg = createAgentMessage("gm", gmPreset, options.cleanAgentReply(cleanGmReply));
  const afterGmMessages = [...options.initialMessages, gmMsg];
  options.publishMessages(afterGmMessages);
  options.scrollToBottom();

  const companions = shuffle(
    options.activeAgents.filter((id) => id !== "user" && id !== "gm")
  );

  return runAgentReplySequence({
    ...options,
    agentIds: companions,
    gameMode: "trpg",
    gameState: options.trpgState,
    messages: afterGmMessages,
    delayMs: 600,
  });
}

interface AgentReplySequenceOptions extends AgentTurnRuntime {
  agentIds: string[];
  gameMode: GameMode;
  gameState: TRPGState | null;
  messages: DialogueMessage[];
  delayMs: number;
}

async function runAgentReplySequence(
  options: AgentReplySequenceOptions
): Promise<DialogueMessage[]> {
  let currentMessages = [...options.messages];

  for (const agentId of options.agentIds) {
    const preset = options.characterPool[agentId];
    if (!preset) continue;

    const companionPrompt = synthesizeSystemPrompt(
      preset,
      options.gameMode,
      options.gameState,
      agentId,
      options.getNamesMap()
    );
    const reply = await options.fetchAgentResponse(agentId, companionPrompt, currentMessages);
    const companionMsg = createAgentMessage(
      agentId,
      preset,
      options.cleanAgentReply(reply)
    );

    currentMessages = [...currentMessages, companionMsg];
    options.publishMessages(currentMessages);
    options.scrollToBottom();

    if (agentId === "elaina") {
      options.onElainaReply(reply);
    }

    await delay(options.delayMs);
  }

  return currentMessages;
}

function createAgentMessage(
  sender: string,
  preset: Pick<CharacterCard, "name" | "emoji" | "color">,
  text: string
): DialogueMessage {
  return {
    id: `msg_${Date.now()}_${sender}`,
    sender,
    name: preset.name,
    emoji: preset.emoji,
    color: preset.color,
    text,
    timestamp: new Date().toISOString(),
  };
}

function shuffle<T>(items: T[]): T[] {
  const result = [...items];
  for (let i = result.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    const temp = result[i];
    result[i] = result[j];
    result[j] = temp;
  }
  return result;
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
