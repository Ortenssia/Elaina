import type { RpAlternativeState, RpSessionState } from "./commandBus";

export const DEFAULT_ROLEPLAY_SESSION_ID = "roleplay.default";

export const canonicalRoleplayAlternatives = (
  session: RpSessionState | null,
): RpAlternativeState[] => {
  if (!session) return [];
  const branch = session.branches.find((candidate) => candidate.id === session.activeBranchId);
  if (!branch) return [];
  const alternatives = new Map(session.alternatives.map((candidate) => [candidate.id, candidate]));
  return branch.selectedAlternativeIds
    .map((id) => alternatives.get(id))
    .filter((candidate): candidate is RpAlternativeState => Boolean(candidate));
};
