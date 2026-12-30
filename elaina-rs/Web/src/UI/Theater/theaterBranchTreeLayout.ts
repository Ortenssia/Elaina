import type { TheaterStoryNode } from "../../Service/theaterApi";

export type BranchNodeOrigin = "fork" | "reroll" | null;

export interface BranchForkOption {
  /** 1-based display index among real branches descending from this fork point. */
  branchIndex: number;
  /** First chapter node of this branch. */
  firstNode: TheaterStoryNode;
  /** Deepest leaf (or active leaf when onActivePath) along this branch. */
  leafNodeId: string;
  /** Number of non-draft chapters along the deepest spine of this branch (starting from firstNode). */
  chapterCount: number;
  /** True when the currently active storyline follows this branch. */
  onActivePath: boolean;
  /** True when stamped `elaina_branch_origin = "fork"` by an explicit branch action. */
  isExplicitFork: boolean;
}

export interface BranchTreeLayoutRow {
  node: TheaterStoryNode;
  row: number;
  depth: number;
  lane: number;
  parentRow: number | null;
  parentLane: number | null;
  /** Index among all raw siblings sharing the same parentId (0-based). */
  siblingIndex: number;
  /** Count of all raw siblings sharing the same parentId. */
  siblingCount: number;
  /** Index among folded/reroll draft siblings attached to this chapter (0-based). */
  draftIndex: number;
  /** Total sibling drafts in this chapter's draft group. */
  draftCount: number;
  /** Number of reroll/edited-reroll drafts folded under this representative node. */
  foldedDraftCount: number;
  /** Stable key identifying this parent slot's draft group (`${parentId ?? '__root__'}`). */
  draftGroupKey: string;
  /** True when this node is a reroll / edited-reroll draft (never counted as a fork branch). */
  isRerollDraft: boolean;
  /** True when this node has >= 2 distinct real story branches (explicit forks / multi-chapter splits). */
  isForkPoint: boolean;
  /** Number of real story branches descending from this fork point (0 when !isForkPoint). */
  forkBranchCount: number;
  /** Precomputed summary of each branch descending from this fork point (empty when !isForkPoint). */
  forkBranches: BranchForkOption[];
  /** True when this node is the first chapter of one branch descending from a true fork point. */
  isBranchStart: boolean;
  /** 1-based index among real branches at its fork point (0 when !isBranchStart). */
  branchIndex: number;
  /** Total real branches at its fork point (0 when !isBranchStart). */
  branchCount: number;
  /** Parent fork node ID when this node is a branch start (null for root-level forks). */
  forkedFromNodeId: string | null;
  /** 0-based depth of the parent fork node (null for root-level forks). */
  forkedFromDepth: number | null;
  hasChildren: boolean;
  onActivePath: boolean;
  isCurrentPage: boolean;
}

export interface BranchTreeLayoutOptions {
  showRerollDrafts?: boolean;
  expandedDraftGroupKeys?: ReadonlySet<string>;
}

export interface BranchTreeLayoutResult {
  rows: BranchTreeLayoutRow[];
  maxLane: number;
  forkPointCount: number;
  foldedRerollDraftCount: number;
  totalRerollDraftCount: number;
  hasRootFork: boolean;
  rootForkBranches: BranchForkOption[];
}

export function getBranchNodeOrigin(node: TheaterStoryNode): BranchNodeOrigin {
  const raw = node.extra?.elaina_branch_origin;
  if (raw === "fork" || raw === "reroll") return raw;
  return null;
}

export function buildTheaterBranchTreeLayout(
  nodes: TheaterStoryNode[],
  activeLeafId?: string | null,
  currentPageNodeId?: string | null,
  options: BranchTreeLayoutOptions = {},
): BranchTreeLayoutResult {
  if (nodes.length === 0) {
    return {
      rows: [],
      maxLane: 0,
      forkPointCount: 0,
      foldedRerollDraftCount: 0,
      totalRerollDraftCount: 0,
      hasRootFork: false,
      rootForkBranches: [],
    };
  }

  const showRerollDrafts = Boolean(options.showRerollDrafts);
  const expandedDraftGroupKeys = options.expandedDraftGroupKeys;

  const byId = new Map<string, TheaterStoryNode>();
  const childrenMap = new Map<string | null, TheaterStoryNode[]>();
  for (const n of nodes) {
    byId.set(n.id, n);
    const pid = n.parentId ?? null;
    const list = childrenMap.get(pid) ?? [];
    list.push(n);
    childrenMap.set(pid, list);
  }

  // Trace active path from activeLeafId up to root.
  const activePathSet = new Set<string>();
  let cursor: string | null = activeLeafId ?? nodes[nodes.length - 1]?.id ?? null;
  while (cursor && !activePathSet.has(cursor)) {
    activePathSet.add(cursor);
    cursor = byId.get(cursor)?.parentId ?? null;
  }

  // Classify reroll / edited-reroll drafts vs genuine story branches:
  // 1. Any node stamped `elaina_branch_origin === "reroll"` (from `重演` / `润色 + 再演` / greeting reroll)
  //    is ALWAYS a draft when it has siblings and NEVER creates a fork point.
  // 2. Any node stamped `elaina_branch_origin === "fork"` (from explicit `从此分岔` / `从此续写` /
  //    branching from history) is ALWAYS a real branch, even as a 1-turn off-active leaf.
  // 3. For legacy pre-stamp archives (`origin === null`), any off-active dead leaf sibling
  //    (`!hasChildren && !onActivePath && !isCurrentPage`) is folded as a draft regardless of
  //    whether its userInput was edited (`润色`) before re-rolling.
  const draftNodeIds = new Set<string>();
  const foldableDraftIds = new Set<string>();
  const draftGroupMeta = new Map<
    string,
    {
      draftIndex: number;
      draftCount: number;
      draftGroupKey: string;
      foldedDraftIds: string[];
    }
  >();
  const forkBranchesByParent = new Map<string | null, BranchForkOption[]>();
  const branchStartMeta = new Map<
    string,
    {
      branchIndex: number;
      branchCount: number;
      forkedFromNodeId: string | null;
    }
  >();

  let totalRerollDraftCount = 0;

  // Helper to compute deepest non-draft chapter count + target leaf along a branch.
  const measureBranch = (
    startNode: TheaterStoryNode,
  ): { chapterCount: number; leafNodeId: string } => {
    let bestDepth = 1;
    let bestLeaf = startNode.id;
    const stack: Array<{ node: TheaterStoryNode; depth: number }> = [{ node: startNode, depth: 1 }];
    const seen = new Set<string>();
    while (stack.length > 0) {
      const cur = stack.pop()!;
      if (seen.has(cur.node.id)) continue;
      seen.add(cur.node.id);
      if (cur.depth > bestDepth || (activePathSet.has(cur.node.id) && cur.node.id === activeLeafId)) {
        bestDepth = cur.depth;
        bestLeaf = cur.node.id;
      }
      const kids = (childrenMap.get(cur.node.id) ?? []).filter((k) => {
        const ko = getBranchNodeOrigin(k);
        if (ko === "reroll" && !activePathSet.has(k.id)) return false;
        return true;
      });
      for (const k of kids) {
        stack.push({ node: k, depth: cur.depth + 1 });
      }
    }
    if (activePathSet.has(startNode.id) && activeLeafId) {
      bestLeaf = activeLeafId;
    }
    return { chapterCount: bestDepth, leafNodeId: bestLeaf };
  };

  for (const [parentId, rawChildren] of childrenMap.entries()) {
    const groupKey = `${parentId ?? "__root__"}`;
    if (rawChildren.length <= 1) {
      if (rawChildren.length === 1) {
        draftGroupMeta.set(rawChildren[0].id, {
          draftIndex: 0,
          draftCount: 1,
          draftGroupKey: groupKey,
          foldedDraftIds: [],
        });
      }
      continue;
    }

    const realBranches: TheaterStoryNode[] = [];
    const slotDrafts: TheaterStoryNode[] = [];

    for (const child of rawChildren) {
      const origin = getBranchNodeOrigin(child);
      const childHasKids = (childrenMap.get(child.id)?.length ?? 0) > 0;
      const isActiveOrCurrent = activePathSet.has(child.id) || child.id === currentPageNodeId;

      if (origin === "reroll") {
        // Explicit regenerate / reroll (even after 润色): NEVER a fork branch.
        draftNodeIds.add(child.id);
        slotDrafts.push(child);
        if (!isActiveOrCurrent && !childHasKids) {
          foldableDraftIds.add(child.id);
          totalRerollDraftCount += 1;
        }
      } else if (origin === "fork") {
        // Explicit user fork: ALWAYS a real branch.
        realBranches.push(child);
      } else {
        // Legacy untagged node: off-active dead leaf siblings fold as drafts (even if prompt was edited).
        if (!isActiveOrCurrent && !childHasKids) {
          draftNodeIds.add(child.id);
          foldableDraftIds.add(child.id);
          slotDrafts.push(child);
          totalRerollDraftCount += 1;
        } else {
          realBranches.push(child);
        }
      }
    }

    // Safety fallback: if every sibling was classified as foldable draft (e.g. an off-branch
    // leaf that was only rerolled), promote the last one as the single visible representative.
    if (realBranches.length === 0 && slotDrafts.length > 0) {
      const rep =
        slotDrafts.find((c) => activePathSet.has(c.id) || c.id === currentPageNodeId) ??
        slotDrafts[slotDrafts.length - 1];
      realBranches.push(rep);
      draftNodeIds.delete(rep.id);
      if (foldableDraftIds.delete(rep.id)) {
        totalRerollDraftCount = Math.max(0, totalRerollDraftCount - 1);
      }
      const idxInDrafts = slotDrafts.indexOf(rep);
      if (idxInDrafts >= 0) slotDrafts.splice(idxInDrafts, 1);
    }

    // Attach foldable drafts onto the primary representative sibling in this slot.
    const primaryRep =
      realBranches.find((c) => activePathSet.has(c.id) || c.id === currentPageNodeId) ??
      realBranches[0] ??
      rawChildren[0];
    const foldableIdsForSlot = slotDrafts
      .filter((d) => foldableDraftIds.has(d.id))
      .map((d) => d.id);

    rawChildren.forEach((c, idx) => {
      draftGroupMeta.set(c.id, {
        draftIndex: idx,
        draftCount: rawChildren.length,
        draftGroupKey: groupKey,
        foldedDraftIds: c.id === primaryRep.id ? foldableIdsForSlot : [],
      });
    });

    // Only >= 2 non-reroll real branches form a genuine fork point.
    if (realBranches.length >= 2) {
      const sortedBranches = [...realBranches].sort((a, b) => {
        const aAct = activePathSet.has(a.id) ? 0 : 1;
        const bAct = activePathSet.has(b.id) ? 0 : 1;
        return aAct - bAct;
      });
      const optionsList: BranchForkOption[] = sortedBranches.map((branchChild, idx) => {
        const measured = measureBranch(branchChild);
        branchStartMeta.set(branchChild.id, {
          branchIndex: idx + 1,
          branchCount: sortedBranches.length,
          forkedFromNodeId: parentId,
        });
        return {
          branchIndex: idx + 1,
          firstNode: branchChild,
          leafNodeId: measured.leafNodeId,
          chapterCount: measured.chapterCount,
          onActivePath: activePathSet.has(branchChild.id),
          isExplicitFork: getBranchNodeOrigin(branchChild) === "fork",
        };
      });
      forkBranchesByParent.set(parentId, optionsList);
    }
  }

  // DFS pre-order prioritizing the active path first so the main trunk stays straight on lane 0.
  const ordered: BranchTreeLayoutRow[] = [];
  const visited = new Set<string>();
  const subtreeEndRowById = new Map<string, number>();
  let foldedRerollDraftCount = 0;

  const isNodeVisible = (nodeId: string): boolean => {
    if (!foldableDraftIds.has(nodeId)) return true;
    if (showRerollDrafts) return true;
    const meta = draftGroupMeta.get(nodeId);
    return Boolean(meta && expandedDraftGroupKeys?.has(meta.draftGroupKey));
  };

  const visit = (
    node: TheaterStoryNode,
    depth: number,
    parentRow: number | null,
    siblingIndex: number,
    siblingCount: number,
  ) => {
    if (visited.has(node.id)) return;
    visited.add(node.id);

    const rawChildren = childrenMap.get(node.id) ?? [];
    const visibleChildren = rawChildren.filter((c) => isNodeVisible(c.id));
    const dMeta = draftGroupMeta.get(node.id);
    const hiddenDraftCountForNode =
      dMeta && !showRerollDrafts && !expandedDraftGroupKeys?.has(dMeta.draftGroupKey)
        ? dMeta.foldedDraftIds.length
        : 0;
    foldedRerollDraftCount += hiddenDraftCountForNode;

    const forkBranches = forkBranchesByParent.get(node.id) ?? [];
    const bMeta = branchStartMeta.get(node.id);
    const myRow = ordered.length;

    ordered.push({
      node,
      row: myRow,
      depth,
      lane: activePathSet.has(node.id) ? 0 : -1,
      parentRow,
      parentLane: null,
      siblingIndex,
      siblingCount,
      draftIndex: dMeta?.draftIndex ?? siblingIndex,
      draftCount: dMeta?.draftCount ?? 1,
      foldedDraftCount: dMeta?.foldedDraftIds.length ?? 0,
      draftGroupKey: dMeta?.draftGroupKey ?? `${node.parentId ?? "__root__"}`,
      isRerollDraft: draftNodeIds.has(node.id),
      isForkPoint: forkBranches.length >= 2,
      forkBranchCount: forkBranches.length,
      forkBranches,
      isBranchStart: Boolean(bMeta),
      branchIndex: bMeta?.branchIndex ?? 0,
      branchCount: bMeta?.branchCount ?? 0,
      forkedFromNodeId: bMeta?.forkedFromNodeId ?? null,
      forkedFromDepth: bMeta?.forkedFromNodeId ? Math.max(0, depth - 1) : null,
      hasChildren: rawChildren.length > 0,
      onActivePath: activePathSet.has(node.id),
      isCurrentPage: node.id === currentPageNodeId,
    });

    const sortedChildren = [...visibleChildren].sort((a, b) => {
      const aAct = activePathSet.has(a.id) ? 0 : 1;
      const bAct = activePathSet.has(b.id) ? 0 : 1;
      if (aAct !== bAct) return aAct - bAct;
      const aDraft = draftNodeIds.has(a.id) ? 1 : 0;
      const bDraft = draftNodeIds.has(b.id) ? 1 : 0;
      return aDraft - bDraft;
    });

    for (const child of sortedChildren) {
      const origIdx = rawChildren.findIndex((c) => c.id === child.id);
      visit(child, depth + 1, myRow, origIdx, rawChildren.length);
    }

    subtreeEndRowById.set(node.id, ordered.length - 1);
  };

  const roots = childrenMap.get(null) ?? [];
  const visibleRoots = roots.filter((r) => isNodeVisible(r.id));
  const sortedRoots = [...visibleRoots].sort((a, b) => {
    const aAct = activePathSet.has(a.id) ? 0 : 1;
    const bAct = activePathSet.has(b.id) ? 0 : 1;
    if (aAct !== bAct) return aAct - bAct;
    const aDraft = draftNodeIds.has(a.id) ? 1 : 0;
    const bDraft = draftNodeIds.has(b.id) ? 1 : 0;
    return aDraft - bDraft;
  });

  for (const root of sortedRoots) {
    const origIdx = roots.findIndex((r) => r.id === root.id);
    visit(root, 0, null, origIdx, roots.length);
  }

  for (const n of nodes) {
    if (!visited.has(n.id) && isNodeVisible(n.id)) {
      visit(n, 0, null, 0, 1);
    }
  }

  // Compact interval-based lane allocator with lane recycling.
  const laneSpans = new Map<number, Array<[number, number]>>();
  const reserveLane = (lane: number, start: number, end: number) => {
    const spans = laneSpans.get(lane) ?? [];
    spans.push([start, end]);
    laneSpans.set(lane, spans);
  };
  const allocateLane = (start: number, end: number, minLane: number): number => {
    for (let lane = minLane; lane < 64; lane += 1) {
      const spans = laneSpans.get(lane);
      const overlaps = spans?.some(([s, e]) => start <= e && end >= s) ?? false;
      if (!overlaps) {
        reserveLane(lane, start, end);
        return lane;
      }
    }
    reserveLane(64, start, end);
    return 64;
  };

  let maxUsedLane = 0;
  const firstChildAssignedForParent = new Set<number>();

  for (const item of ordered) {
    if (item.onActivePath) {
      item.lane = 0;
      if (item.parentRow !== null) {
        item.parentLane = ordered[item.parentRow].lane;
        firstChildAssignedForParent.add(item.parentRow);
      }
      continue;
    }

    const parent = item.parentRow !== null ? ordered[item.parentRow] : null;
    item.parentLane = parent ? parent.lane : null;

    if (parent && !parent.onActivePath && !firstChildAssignedForParent.has(parent.row)) {
      firstChildAssignedForParent.add(parent.row);
      item.lane = parent.lane;
    } else {
      const spanStart = parent ? parent.row : item.row;
      const spanEnd = subtreeEndRowById.get(item.node.id) ?? item.row;
      item.lane = allocateLane(spanStart, spanEnd, 1);
      if (parent) {
        firstChildAssignedForParent.add(parent.row);
      }
    }
    maxUsedLane = Math.max(maxUsedLane, item.lane);
  }

  let forkPointCount = 0;
  for (const item of ordered) {
    if (item.isForkPoint) forkPointCount += 1;
  }

  const rootForkBranches = forkBranchesByParent.get(null) ?? [];

  return {
    rows: ordered,
    maxLane: maxUsedLane,
    forkPointCount,
    foldedRerollDraftCount,
    totalRerollDraftCount,
    hasRootFork: rootForkBranches.length >= 2,
    rootForkBranches,
  };
}
