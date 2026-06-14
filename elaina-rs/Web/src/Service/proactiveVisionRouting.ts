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
