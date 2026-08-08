import { type CharacterCard } from "./agents";

export function buildFreeChatWelcomeText(
  chosenAgentIds: string[],
  characterPool: Record<string, CharacterCard>
): string {
  const companionNames = chosenAgentIds
    .map((id) => characterPool[id]?.name || id)
    .join("、");

  return `欢迎来到沉浸式 RP 剧场。当前受管角色：${companionNames}。角色卡、世界书、场景状态、候选分支与即时语音均由同一权威会话处理。`;
}
