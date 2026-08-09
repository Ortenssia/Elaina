import type { DialogueTurnContext } from "./commandBus";

export const TIMED_ROAST_TURN_CONTEXT: DialogueTurnContext = {
  origin: "timed_roast",
  tool_policy: {
    allowed_capabilities: [],
    max_tool_calls: 0,
  },
};

export const visionFollowUpPrompt = (followUpKind?: string): string =>
  followUpKind === "proactive_roast"
    ? "请根据刚才看到的桌面整体氛围，进行一次简短、友善的定时围观吐槽。不要声称看到了摘要之外的细节。"
    : "回应你刚才看到的画面。";

export const isProactiveRoastFollowUp = (followUpKind?: string): boolean =>
  followUpKind === "proactive_roast";

let dialogueGeneration = 0;
let armedVisionFollowUpGeneration: number | null = null;

export const invalidateDelayedProactiveDialogue = () => {
  dialogueGeneration += 1;
  armedVisionFollowUpGeneration = null;
  return dialogueGeneration;
};

export const captureProactiveDialogueGeneration = () => dialogueGeneration;

export const isProactiveDialogueGenerationCurrent = (generation: number) => (
  generation === dialogueGeneration
);

export const armProactiveVisionFollowUp = (generation: number) => {
  if (!isProactiveDialogueGenerationCurrent(generation)) return false;
  armedVisionFollowUpGeneration = generation;
  return true;
};

export const takeProactiveVisionFollowUpGeneration = () => {
  const generation = armedVisionFollowUpGeneration;
  armedVisionFollowUpGeneration = null;
  return generation !== null && isProactiveDialogueGenerationCurrent(generation)
    ? generation
    : null;
};
