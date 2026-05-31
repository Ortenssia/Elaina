import { type CharacterCard } from "./agents";
import { type GameMode, type TRPGState, type WerewolfState } from "./games";
import { buildFreeChatWelcomeText } from "./freeChatRules";
import { buildTrpgIntroText, createTrpgInitialState } from "./trpgRules";
import { createWerewolfInitialState } from "./werewolfRules";

export type GameTransitionFlash = "day" | "night";
export type GameStartSound = "click" | "nightfall";

export interface GameMessageTemplate {
  sender: string;
  name: string;
  emoji: string;
  color: string;
  text: string;
}

export interface GameStartOptions {
  characterPool: Record<string, CharacterCard>;
  chosenAgentIds: string[];
  werewolfPlayerCount?: number;
  werewolfPlayerRoleChoice?: string;
  currentWerewolfRoleChoice: string;
}

export interface GameStartResult {
  activeAgents: string[];
  message: GameMessageTemplate;
  sound: GameStartSound;
  transitionFlash: GameTransitionFlash;
  transitionDurationMs: number;
  systemTts: {
    text: string;
    mood: string;
  };
  trpgState?: TRPGState;
  werewolfState?: WerewolfState;
  werewolfRoleChoice?: string;
  resetWitchControls?: boolean;
  rulesModalMode?: "trpg" | "werewolf";
}

export interface GameModeDefinition {
  mode: GameMode;
  start(options: GameStartOptions): GameStartResult;
}

export const GAME_MODE_REGISTRY: Record<GameMode, GameModeDefinition> = {
  free_chat: {
    mode: "free_chat",
    start: ({ characterPool, chosenAgentIds }) => ({
      activeAgents: chosenAgentIds,
      message: {
        sender: "gm",
        name: "系统广播",
        emoji: "📢",
        color: "rgba(120, 120, 120, 0.2)",
        text: buildFreeChatWelcomeText(chosenAgentIds, characterPool),
      },
      sound: "click",
      transitionFlash: "day",
      transitionDurationMs: 900,
      systemTts: {
        text: "おしゃ边りを始めましょう、旅人さん！",
        mood: "Happy",
      },
    }),
  },
  trpg: {
    mode: "trpg",
    start: ({ characterPool, chosenAgentIds }) => {
      const companionNames = chosenAgentIds
        .map((id) => characterPool[id]?.name || id)
        .join("、");

      return {
        activeAgents: chosenAgentIds,
        trpgState: createTrpgInitialState(),
        message: {
          sender: "gm",
          name: "叙事旁白 / KP",
          emoji: "📖",
          color: "rgba(234, 179, 8, 0.25)",
          text: buildTrpgIntroText(companionNames),
        },
        sound: "click",
        transitionFlash: "day",
        transitionDurationMs: 900,
        systemTts: {
          text: "新しい冒険的始まりですね。楽しみです！",
          mood: "Happy",
        },
        rulesModalMode: "trpg",
      };
    },
  },
  werewolf: {
    mode: "werewolf",
    start: ({
      characterPool,
      chosenAgentIds,
      werewolfPlayerCount,
      werewolfPlayerRoleChoice,
      currentWerewolfRoleChoice,
    }) => {
      const playerCount = werewolfPlayerCount || 5;
      const roleChoice = werewolfPlayerRoleChoice || currentWerewolfRoleChoice;
      const { state, activeAgents } = createWerewolfInitialState(
        playerCount,
        chosenAgentIds,
        roleChoice
      );
      const participantNames = activeAgents
        .map((id) => characterPool[id]?.name || id)
        .join("、");

      return {
        activeAgents,
        werewolfState: state,
        werewolfRoleChoice: werewolfPlayerRoleChoice,
        resetWitchControls: true,
        message: {
          sender: "gm",
          name: "法官 GM",
          emoji: "⚖️",
          color: "rgba(234, 179, 8, 0.25)",
          text: `【狼人杀 ${playerCount}人局】\n游戏正式开始！你的身份是：【${state.playerRole}】。参战人员：${participantNames}。\n\n法官 GM: 天黑请闭眼！狼人与预言家请在夜晚进行行动。（请在侧边栏选择对象进行夜晚行动）`,
        },
        sound: "nightfall",
        transitionFlash: "night",
        transitionDurationMs: 1000,
        systemTts: {
          text: "人狼ゲームを始めましょう！",
          mood: "Normal",
        },
        rulesModalMode: "werewolf",
      };
    },
  },
};

export function startGameMode(
  mode: GameMode,
  options: GameStartOptions
): GameStartResult {
  return GAME_MODE_REGISTRY[mode].start(options);
}
