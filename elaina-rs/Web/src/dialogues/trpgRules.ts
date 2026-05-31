import { INITIAL_TRPG_STATE, type TRPGState } from "./games";

export interface TrpgStateChange {
  hpChange: number;
  sanChange: number;
  addInventory: string[];
  removeInventory: string[];
}

export interface TrpgRollOutcome {
  diceType: 20 | 100;
  roll: number;
  quality: string;
  text: string;
  hpChange: number;
  sanChange: number;
}

export function createTrpgInitialState(): TRPGState {
  return {
    ...INITIAL_TRPG_STATE,
    inventory: [...INITIAL_TRPG_STATE.inventory],
    gameLog: [...INITIAL_TRPG_STATE.gameLog],
  };
}

export function parseTrpgStateChange(text: string): TrpgStateChange | null {
  const match = text.match(/\[STATE_CHANGE\]\s*([^\n\r\]]+)/i);
  if (!match) return null;

  const change: TrpgStateChange = {
    hpChange: 0,
    sanChange: 0,
    addInventory: [],
    removeInventory: [],
  };

  for (const part of match[1].split(",")) {
    const splitPart = part.split(":");
    if (splitPart.length < 2) continue;

    const key = splitPart[0].trim().toUpperCase();
    const val = splitPart[1].trim();
    if (!key || !val) continue;

    if (key === "HP") {
      change.hpChange = parseInt(val, 10) || 0;
    } else if (key === "SAN") {
      change.sanChange = parseInt(val, 10) || 0;
    } else if (key === "ADD_INVENTORY" || key === "ADD") {
      change.addInventory.push(val);
    } else if (key === "REMOVE_INVENTORY" || key === "REMOVE") {
      change.removeInventory.push(val);
    }
  }

  return change;
}

export function applyTrpgStateChange(
  state: TRPGState,
  change: TrpgStateChange
): TRPGState {
  let inventory = [...state.inventory];

  for (const item of change.addInventory) {
    if (!inventory.includes(item)) {
      inventory.push(item);
    }
  }

  for (const item of change.removeInventory) {
    inventory = inventory.filter((existing) => existing !== item);
  }

  return {
    ...state,
    hp: clamp(state.hp + change.hpChange, 0, 15),
    san: clamp(state.san + change.sanChange, 0, 100),
    inventory,
  };
}

export function stripTrpgStateChange(text: string): string {
  return text.replace(/\[STATE_CHANGE\]\s*[^\n\r\]]+/gi, "").trim();
}

export function rollTrpgDice(diceType: 20 | 100): TrpgRollOutcome {
  const roll = Math.floor(Math.random() * diceType) + 1;
  let quality = "";
  let hpChange = 0;
  let sanChange = 0;

  if (diceType === 20) {
    if (roll === 20) quality = " (⭐ 大成功！)";
    else if (roll === 1) {
      quality = " (💀 大失败！)";
      hpChange = -2;
      sanChange = -5;
    } else if (roll >= 15) quality = " (极佳判定)";
    else if (roll <= 5) quality = " (勉强失败)";
  } else {
    if (roll <= 5) quality = " (⭐ 绝妙判定！)";
    else if (roll >= 95) quality = " (💀 厄运缠身！)";
  }

  return {
    diceType,
    roll,
    quality,
    text: `🎲 投掷 D${diceType}，点数为：${roll}${quality}`,
    hpChange,
    sanChange,
  };
}

export function applyTrpgRollState(
  state: TRPGState,
  outcome: TrpgRollOutcome
): TRPGState {
  if (outcome.hpChange === 0 && outcome.sanChange === 0) {
    return state;
  }

  return {
    ...state,
    hp: clamp(state.hp + outcome.hpChange, 0, 15),
    san: clamp(state.san + outcome.sanChange, 0, 100),
  };
}

export function buildTrpgIntroText(companionNames: string): string {
  return `【魔女冒险模组：荆棘之谜】\n天空下着密密细雨，你们站在森林深处一座长长荆棘覆盖的地下遗迹入口前。石门上刻着奇异的魔力符号，似乎需要特定的方式才能开启。空气中弥漫着潮湿的泥土与远古魔法的味道。\n\nKP: 旅行者，你和同行的伙伴（${companionNames}）打算如何行动？（你可以选择调查石门，或尝试使用物理/魔力破门，也可以点击侧边栏掷骰子来进行属性判定）`;
}

export function buildTrpgRollInstruction(rollText: string): string {
  return `\n【重要指令】用户刚进行了一次投骰判定，结果为 ${rollText}。请根据点数描述动作的实际成败及场景改变，并在回答末尾输出状态变化格式。`;
}

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}
