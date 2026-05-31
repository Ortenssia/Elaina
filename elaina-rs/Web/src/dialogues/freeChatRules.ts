import { type CharacterCard } from "./agents";

const STATIC_TRIGGER_NAMES: Record<string, string[]> = {
  elaina: ["伊蕾娜", "elaina"],
  saya: ["沙耶", "saya"],
  amnesia: ["艾姆妮西亚", "amnesia"],
  sheila: ["席拉", "sheila"],
  fran: ["芙兰", "fran"],
  mina: ["米娜", "mina"],
  estelle: ["艾丝黛儿", "estelle"],
};

export function determineFreeChatRepliers(
  text: string,
  activeIds: string[],
  characterPool: Record<string, CharacterCard>
): string[] {
  const lowerText = text.toLowerCase();
  const namesMap = buildTriggerNameMap(characterPool);
  const mentionedIds = activeIds.filter((id) => {
    const triggers = namesMap[id] || [id.toLowerCase()];
    return triggers.some((trigger) => lowerText.includes(trigger));
  });

  let repliers: string[] = [];

  if (mentionedIds.length > 0) {
    repliers = [...mentionedIds];
    const others = activeIds.filter((id) => !mentionedIds.includes(id));
    for (const id of shuffle(others)) {
      if (Math.random() < 0.3) {
        repliers.push(id);
      }
    }
  } else {
    const shuffled = shuffle(activeIds);
    const subsetSize = Math.floor(Math.random() * shuffled.length) + 1;
    repliers = shuffled.slice(0, subsetSize);

    if (activeIds.includes("elaina") && !repliers.includes("elaina") && Math.random() < 0.5) {
      repliers.push("elaina");
    }
  }

  return Array.from(new Set(repliers));
}

export function buildFreeChatWelcomeText(
  chosenAgentIds: string[],
  characterPool: Record<string, CharacterCard>
): string {
  const companionNames = chosenAgentIds
    .map((id) => characterPool[id]?.name || id)
    .join("、");

  return `欢迎来到星辰之屑对话大厅。你已和伙伴们（${companionNames}）进入了群聊房间。你可以自由地打字交流，她们会轮流作出反应哦。`;
}

function buildTriggerNameMap(
  characterPool: Record<string, CharacterCard>
): Record<string, string[]> {
  const namesMap: Record<string, string[]> = { ...STATIC_TRIGGER_NAMES };

  for (const [id, preset] of Object.entries(characterPool)) {
    if (!namesMap[id]) {
      namesMap[id] = [preset.name.toLowerCase(), id.toLowerCase()];
    }
  }

  return namesMap;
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
