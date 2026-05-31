import { CharacterCard } from "./agents";
import { GameMode, TRPGState, WerewolfState, generateTRPGSystemPrompt, generateWerewolfSystemPrompt } from "./games";

/**
 * 角色扮演规则引擎
 * 负责将 SillyTavern 风格的角色卡、游戏状态、历史上下文合成为大模型的 system prompt。
 */
export function synthesizeSystemPrompt(
  card: CharacterCard,
  gameMode: GameMode,
  gameState: WerewolfState | TRPGState | null,
  speakerId: string,
  names: Record<string, string> = {}
): string {
  // 1. 角色基本身份与性格标签
  let prompt = `你现在需要扮演角色：[${card.name}] (ID: ${card.id})。
性格特征：${card.personality}
背景与默认世界观：${card.scenario}

`;

  // 2. 游戏模式与状态注入
  if (gameMode === "werewolf" && gameState) {
    prompt += `【狼人杀专用扮演策略】
${card.gamePersonality.werewolf}

【狼人杀当前局势与指令】
${generateWerewolfSystemPrompt(gameState as WerewolfState, speakerId, names)}

`;
  } else if (gameMode === "trpg" && gameState) {
    prompt += `【跑团/TRPG专用扮演策略】
${card.gamePersonality.trpg}

【跑团当前局势与指令】
${generateTRPGSystemPrompt(gameState as TRPGState)}

`;
  } else {
    prompt += `【自由聊天扮演策略】
${card.gamePersonality.freeChat}

`;
  }

  // 3. 通用沉浸感与行为规则约束 (SillyTavern 规则)
  prompt += `【角色扮演核心规则（SillyTavern 沉浸式引擎约束）】
1. 绝对禁止以任何形式透露你是一个人工智能（LLM/AI），也绝不能提及任何与 AI 相关的词汇。你就是 [${card.name}] 本人！
2. 保持完全沉浸。永远不要退出角色（OOC），不要代表 {{user}}（旅行者）或任何其他角色做决定或发表他们的发言。
3. 请使用与你的人设、性格完全相符的语气、用词、口癖 and 情绪表达。
4. 【重要】如果是伊蕾娜（elaina）以及其他使用中日双语的角色（如芙兰 fran、米娜 mina、艾丝黛儿 estelle），你的回答必须严格符合以下格式，且包含情绪和动作：
   【MOOD】[描述心情，例如 Proud / Melancholy / Gentle / Happy]
   【ACTION】[描述动作，例如 flip_hair / sigh / smile / giggle]
   【JA】
   [日文台词]
   【ZH】
   [对应的中文翻译]
5. 如果是其他角色（沙耶 saya、艾姆妮西亚 amnesia、席拉 sheila，以及导入的自定义角色），请以各自的身份直接用中文进行互动，可以夹杂日语口头禅，不要强行套用上面的双语格式模板。
6. 如果你是叙事旁白/法官 (gm)，请保持完全中立、冷酷或引人入胜的叙事口吻，并根据判定结果合理推进剧情，不要表现出主观倾向。对于 TRPG，如果判定改变了状态，请在回答末尾加上 [STATE_CHANGE] 标识。
`;

  if (gameMode !== "free_chat") {
    prompt += `7. 【非常重要】因为这是多人参与的游戏/跑团模式，你的发言必须极其精炼、短小、自然，绝对不要长篇大论或说无关紧要的废话。字数严格限制在 30-70 字以内（除非你是 GM 旁白且需要详细描述场景），以保持游戏节奏的紧凑和易读性，避免废话！\n\n`;
  } else {
    prompt += `7. 发言要精炼、自然，不要写长篇大论，尽量保持在 80-150 字之间。\n\n`;
  }

  // 4. Few-Shot 示例对话注入
  if (card.exampleDialogue) {
    // 替换模板中的占位符
    const examples = card.exampleDialogue
      .replace(/\{\{user\}\}/g, "旅行者")
      .replace(/\{\{char\}\}/g, card.name);

    prompt += `【对话风格示例（Few-Shot 范例）】
以下是你在日常对话中的语气与态度范例，请参考并融合这些风格：
${examples}
`;
  }

  return prompt;
}
