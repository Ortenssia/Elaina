export type GameMode = "free_chat" | "trpg" | "werewolf";

// ── TRPG (跑团) State Definitions ──────────────────────────

export interface TRPGState {
  hp: number;
  san: number;
  inventory: string[];
  currentScene: string;
  gameLog: string[];
}

export const INITIAL_TRPG_STATE: TRPGState = {
  hp: 12,
  san: 60,
  inventory: ["旅行扫帚", "面包x3", "指南针", "防身小刀"],
  currentScene: "魔女遗迹的入口",
  gameLog: ["旅行者与伊蕾娜在森林深处发现了一座被荆棘覆盖的古老魔女地下遗迹..."]
};

// ── Werewolf (狼人杀) State Definitions ──────────────────────

export type WerewolfPhase =
  | "setup"
  | "night_start"
  | "night_wolves"
  | "night_seer"
  | "night_witch"
  | "night_guard"
  | "hunter_shoot"
  | "day_announce"
  | "day_discussion"
  | "day_voting"
  | "game_over";

export interface WerewolfState {
  phase: WerewolfPhase;
  playerRole: string; // e.g. "村民", "预言家", "狼人"
  roles: Record<string, string>; // Map of agent ID -> role name
  alive: Record<string, boolean>; // Map of agent ID -> alive status
  wolfTarget: string | null;
  seerInspectTarget: string | null;
  seerInspectResult: string | null;
  votedOut: string | null;
  round: number;
  narrativeHistory: string[];
  inspections?: Record<string, string>; // inspected character ID -> "好人" or "狼人"
  discussionTurn?: number; // index of player speaking in discussionOrder
  discussionOrder?: string[]; // list of player IDs (including "user") in discussion order
  votes?: Record<string, string>; // voting record: voterId -> votedTargetId
  witchSaveUsed?: boolean;
  witchPoisonUsed?: boolean;
  witchSavedTarget?: string | null;
  witchPoisonedTarget?: string | null;
  hunterShootUsed?: boolean;
  hunterShotTarget?: string | null;
  hunterCanShoot?: boolean;
  hunterNextPhase?: WerewolfPhase;
  guardedTarget?: string | null;
  lastGuardedTarget?: string | null;
}

export function shuffleRolesDynamic(
  playerCount: number,
  chosenAgentIds: string[],
  playerRoleChoice?: string
): Record<string, string> {
  let pool: string[] = [];
  if (playerCount === 4) {
    pool = ["预言家", "狼人", "女巫", "村民"];
  } else if (playerCount === 5) {
    pool = ["预言家", "狼人", "女巫", "村民", "村民"];
  } else if (playerCount === 6) {
    pool = ["预言家", "狼人", "狼人", "女巫", "猎人", "村民"];
  } else if (playerCount === 7) {
    pool = ["预言家", "狼人", "狼人", "女巫", "猎人", "守卫", "村民"];
  } else if (playerCount === 8) {
    pool = ["预言家", "狼人", "狼人", "女巫", "猎人", "守卫", "村民", "村民"];
  } else {
    pool = ["预言家", "狼人", "女巫", "村民", "村民"];
  }

  // Fisher-Yates shuffle
  for (let i = pool.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    const temp = pool[i];
    pool[i] = pool[j];
    pool[j] = temp;
  }

  let targetRole = "";
  if (playerRoleChoice === "seer") targetRole = "预言家";
  else if (playerRoleChoice === "wolf") targetRole = "狼人";
  else if (playerRoleChoice === "villager") targetRole = "村民";
  else if (playerRoleChoice === "witch") targetRole = "女巫";
  else if (playerRoleChoice === "hunter") targetRole = "猎人";
  else if (playerRoleChoice === "guard") targetRole = "守卫";

  // Force selected role to 'user' (index 0) if present in pool
  if (targetRole && pool.includes(targetRole)) {
    const targetIdx = pool.indexOf(targetRole);
    const temp = pool[0];
    pool[0] = pool[targetIdx];
    pool[targetIdx] = temp;
  }

  const activeAgents = chosenAgentIds.slice(0, playerCount - 1);
  const keys = ["user", ...activeAgents];

  const roles: Record<string, string> = {};
  keys.forEach((key, index) => {
    roles[key] = pool[index] || "村民";
  });
  return roles;
}

export const INITIAL_WEREWOLF_STATE: WerewolfState = {
  phase: "setup",
  playerRole: "预言家",
  roles: {
    user: "预言家",
    elaina: "村民",
    saya: "狼人",
    amnesia: "村民",
    sheila: "狼人"
  },
  alive: {
    user: true,
    elaina: true,
    saya: true,
    amnesia: true,
    sheila: true
  },
  wolfTarget: null,
  seerInspectTarget: null,
  seerInspectResult: null,
  votedOut: null,
  round: 1,
  narrativeHistory: ["玩家角色已分配，伊蕾娜、沙耶、艾姆妮西亚、席拉加入对局。法官GM正在准备主持..."],
  inspections: {},
  discussionTurn: 0,
  votes: {}
};

// ── Prompt Generators for Games ──────────────────────────────

export function generateTRPGSystemPrompt(state: TRPGState): string {
  return `当前处于跑团（TRPG）游戏状态！
玩家属性：HP: ${state.hp}/15, SAN值: ${state.san}/100.
玩家行囊物：[${state.inventory.join(", ")}].
当前场景位置：${state.currentScene}.
主持方KP必须按照规则推进，允许玩家投掷D20骰子（1-20，20为大成功，1为大失败）。

作为主持方KP，如果玩家的行为或投骰结果导致了属性变化（如受伤损失HP、受到惊吓损失SAN值，或者得到/消耗了行囊道具），请务必在你的回答末尾加上一个专用的状态更新标识（注意换行并以如下精确格式输出，仅在有变化时输出）：
[STATE_CHANGE] HP: -2, SAN: +5, ADD_INVENTORY: 荆棘钥匙, REMOVE_INVENTORY: 面包

请在此上下文下进行游戏叙事，注意营造奇幻冒险或克苏鲁风味的气氛！`;
}

export function generateWerewolfSystemPrompt(
  state: WerewolfState,
  speakerId: string,
  names: Record<string, string>
): string {
  const getDisplayName = (id: string) => names[id] || (id === "user" ? "旅行者" : id);

  const alivePlayers = Object.entries(state.alive)
    .filter(([_, isAlive]) => isAlive)
    .map(([id]) => getDisplayName(id))
    .join(", ");

  const role = state.roles[speakerId];
  let secretInfo = "";

  if (role === "狼人") {
    const teammates = Object.entries(state.roles)
      .filter(([id, r]) => r === "狼人" && id !== speakerId)
      .map(([id]) => getDisplayName(id))
      .join(", ");
    secretInfo = `你是【狼人 🐺】！你的狼人同伴是：[${teammates || "无"}存活同伴]。你的目标是和同伴一起隐瞒身份并在夜间杀人。`;
  } else if (role === "预言家") {
    const prevInsps = state.inspections
      ? Object.entries(state.inspections)
          .map(([id, r]) => `${getDisplayName(id)}是${r}`)
          .join(", ")
      : "无";
    secretInfo = `你是【预言家 🔮】！你已知的查验情况有：[${prevInsps}]。你的目标是带领好人找出狼人，但要注意保护自己不被狼人杀害。`;
  } else if (role === "女巫") {
    secretInfo = `你是【女巫 🧪】！你有一瓶解药（可以救活夜晚死的人）和一瓶毒药（可以毒杀任意人）。两瓶药每局仅限使用一次。你的目标是合理使用解药与毒药协助好人阵营获胜。解药已用：${state.witchSaveUsed ? "是" : "否"}，毒药已用：${state.witchPoisonUsed ? "是" : "否"}。`;
  } else if (role === "猎人") {
    secretInfo = `你是【猎人 🎯】！当你被狼人袭击咬死或在白天被公投票出时，你可以选择开枪射杀任意一名玩家。但如果是被女巫毒死，则无法开枪。你的目标是在白天带领好人找出狼人，临死前带走最可疑的人。`;
  } else if (role === "守卫") {
    secretInfo = `你是【守卫 🛡️】！你可以每晚守护一名存活玩家（包括自己），使其免受狼人袭击。但你不能连续两晚守护同一个人。你的目标是守护好人阵营（特别是预言家等神职人员）并协助好人获胜。上一晚守护的目标是：[${state.lastGuardedTarget ? getDisplayName(state.lastGuardedTarget) : "无"}]。`;
  } else {
    secretInfo = `你是【村民 🛡️】！你没有任何特殊技能，需要根据大家的发言逻辑找出谁在撒谎，并在投票环节投出狼人。`;
  }

  let phaseContext = "";
  if (state.phase === "night_wolves") {
    phaseContext = "现在是夜晚，狼人们正在密谋袭击。如果你是狼人，请说出你今晚想要袭击哪个好人，并跟同伴讨论商量。";
  } else if (state.phase === "night_guard") {
    phaseContext = "现在是夜晚，作为守卫，你需要选择今晚守护哪位玩家，以防其遭遇狼人杀害。你可以守护自己，但不能连续守护同一个目标。";
  } else if (state.phase === "day_discussion") {
    phaseContext = "现在是白天的讨论发言阶段。所有人依次发表看法。轮到你发言时，请基于历史发言、你的身份和已知线索进行合乎逻辑的推理与辩论。";
  } else if (state.phase === "day_voting") {
    phaseContext = "现在是白天投票阶段。你需要指出你最怀疑谁是狼人，并准备公投他。";
  }

  return `当前处于狼人杀小游戏状态！
你的名字/ID是：${getDisplayName(speakerId)}
你的真实身份是：${role} （请绝对不要直接泄露你的身份，除非你是预言家想要起跳报验人信息）
${secretInfo}
当前回合数：第 ${state.round} 天.
游戏当前阶段：${state.phase}.
存活玩家列表：[${alivePlayers}].
${phaseContext}
请严格扮演你的角色性格与立场进行发言，绝对不要脱离角色设定！发言必须简明扼要、有针对性。`;
}
