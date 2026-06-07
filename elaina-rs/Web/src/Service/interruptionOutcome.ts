import type { DialogueInterruptionResult } from "./commandBus";

export const applyVisibleInterruptionOutcome = (
  outcome: DialogueInterruptionResult,
  setIntimacy: (intimacy: number) => void,
) => {
  if (
    outcome.interruption_kind === "direct_send" &&
    typeof outcome.visible_intimacy === "number" &&
    Number.isFinite(outcome.visible_intimacy)
  ) {
    setIntimacy(outcome.visible_intimacy);
  }
};
