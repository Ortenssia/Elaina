import type { ConversationAlternativeState, ConversationSessionState } from "./commandBus";

export const DEFAULT_STARDUST_SESSION_ID = "stardust.default";

export const canonicalStardustAlternatives = (
  session: ConversationSessionState | null,
): ConversationAlternativeState[] => {
  if (!session) return [];
  const branch = session.branches.find((candidate) => candidate.id === session.activeBranchId);
  if (!branch) return [];
  const alternatives = new Map(session.alternatives.map((candidate) => [candidate.id, candidate]));
  return branch.selectedAlternativeIds
    .map((id) => alternatives.get(id))
    .filter((candidate): candidate is ConversationAlternativeState => Boolean(candidate));
};
