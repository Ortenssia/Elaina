import type { TheaterStoryNode } from "../../Service/theaterApi";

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
  /** Index among siblings sharing the same (parentId, normalized userInput) swipe group (0-based). */
  draftIndex: number;
  /** Total nodes in the same (parentId, normalized userInput) swipe group. */
  draftCount: number;
  /** Number of dead leaf reroll drafts currently folded under this representative node. */
  foldedDraftCount: number;
  /** Stable key identifying this node's swipe/draft group (`${parentId ?? '__root__'}::${promptKey}`). */
  draftGroupKey: string;
  /** True when this node itself is a dead leaf reroll draft (only shown when drafts are expanded). */
  isRerollDraft: boolean;
  /** True when this node has >= 2 distinct real story branches (excluding dead reroll drafts). */
  isForkPoint: boolean;
  /** Number of distinct real story branches descending from this fork point (0 when !isForkPoint). */
  forkBranchCount: number;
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
}

function normalizePromptKey(userInput?: string | null): string {
  return (userInput ?? "").trim();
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

  // Classify same-(parentId, userInput) reroll swipes vs real story branches.
  const deadDraftIds = new Set<string>();
  const draftGroupMeta = new Map<
    string,
    {
      draftIndex: number;
      draftCount: number;
      draftGroupKey: string;
      foldedDraftIds: string[];
    }
  >();
  const forkBranchCountByParent = new Map<string | null, number>();
  const branchStartMeta = new Map<
    string,
    {
      branchIndex: number;
      branchCount: number;
      forkedFromNodeId: string | null;
    }
  >();

  let totalRerollDraftCount = 0;

  for (const [parentId, rawChildren] of childrenMap.entries()) {
    const groups = new Map<string, TheaterStoryNode[]>();
    for (const child of rawChildren) {
      const key = normalizePromptKey(child.userInput);
      const list = groups.get(key) ?? [];
      list.push(child);
      groups.set(key, list);
    }

    for (const [promptKey, group] of groups.entries()) {
      const groupKey = `${parentId ?? "__root__"}::${promptKey}`;
      if (group.length <= 1) {
        draftGroupMeta.set(group[0].id, {
          draftIndex: 0,
          draftCount: 1,
          draftGroupKey: groupKey,
          foldedDraftIds: [],
        });
        continue;
      }

      const retained = group.filter(
        (c) =>
          activePathSet.has(c.id) ||
          c.id === currentPageNodeId ||
          (childrenMap.get(c.id)?.length ?? 0) > 0,
      );
      const retainedSet = new Set(
        retained.length > 0 ? retained.map((c) => c.id) : [group[group.length - 1].id],
      );
      const rep =
        group.find((c) => retainedSet.has(c.id) && (activePathSet.has(c.id) || c.id === currentPageNodeId)) ??
        group.find((c) => retainedSet.has(c.id)) ??
        group[group.length - 1];

      const deadIds: string[] = [];
      group.forEach((c, idx) => {
        const isDead = !retainedSet.has(c.id);
        if (isDead) {
          deadDraftIds.add(c.id);
          deadIds.push(c.id);
          totalRerollDraftCount += 1;
        }
        draftGroupMeta.set(c.id, {
          draftIndex: idx,
          draftCount: group.length,
          draftGroupKey: groupKey,
          foldedDraftIds: [],
        });
      });

      const repMeta = draftGroupMeta.get(rep.id);
      if (repMeta) {
        repMeta.foldedDraftIds = deadIds;
      }
    }

    const realBranches = rawChildren.filter((c) => !deadDraftIds.has(c.id));
    if (realBranches.length >= 2) {
      forkBranchCountByParent.set(parentId, realBranches.length);
      realBranches.forEach((branchChild, idx) => {
        branchStartMeta.set(branchChild.id, {
          branchIndex: idx + 1,
          branchCount: realBranches.length,
          forkedFromNodeId: parentId,
        });
      });
    }
  }

  // DFS pre-order prioritizing the active path first so the main trunk stays straight on lane 0.
  const ordered: BranchTreeLayoutRow[] = [];
  const visited = new Set<string>();
  const rowIndexById = new Map<string, number>();
  const subtreeEndRowById = new Map<string, number>();
  let foldedRerollDraftCount = 0;

  const isDraftVisible = (nodeId: string): boolean => {
    if (!deadDraftIds.has(nodeId)) return true;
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
    const visibleChildren = rawChildren.filter((c) => isDraftVisible(c.id));
    const dMeta = draftGroupMeta.get(node.id);
    const hiddenDraftCountForNode =
      dMeta && !showRerollDrafts && !expandedDraftGroupKeys?.has(dMeta.draftGroupKey)
        ? dMeta.foldedDraftIds.length
        : 0;
    foldedRerollDraftCount += hiddenDraftCountForNode;

    const forkBranchCount = forkBranchCountByParent.get(node.id) ?? 0;
    const bMeta = branchStartMeta.get(node.id);
    const myRow = ordered.length;
    rowIndexById.set(node.id, myRow);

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
      draftGroupKey: dMeta?.draftGroupKey ?? `${node.parentId ?? "__root__"}::${normalizePromptKey(node.userInput)}`,
      isRerollDraft: deadDraftIds.has(node.id),
      isForkPoint: forkBranchCount >= 2,
      forkBranchCount,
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
      const aDraft = deadDraftIds.has(a.id) ? 1 : 0;
      const bDraft = deadDraftIds.has(b.id) ? 1 : 0;
      return aDraft - bDraft;
    });

    for (const child of sortedChildren) {
      const origIdx = rawChildren.findIndex((c) => c.id === child.id);
      visit(child, depth + 1, myRow, origIdx, rawChildren.length);
    }

    subtreeEndRowById.set(node.id, ordered.length - 1);
  };

  const roots = childrenMap.get(null) ?? [];
  const visibleRoots = roots.filter((r) => isDraftVisible(r.id));
  const sortedRoots = [...visibleRoots].sort((a, b) => {
    const aAct = activePathSet.has(a.id) ? 0 : 1;
    const bAct = activePathSet.has(b.id) ? 0 : 1;
    if (aAct !== bAct) return aAct - bAct;
    const aDraft = deadDraftIds.has(a.id) ? 1 : 0;
    const bDraft = deadDraftIds.has(b.id) ? 1 : 0;
    return aDraft - bDraft;
  });

  for (const root of sortedRoots) {
    const origIdx = roots.findIndex((r) => r.id === root.id);
    visit(root, 0, null, origIdx, roots.length);
  }

  // Include any non-draft orphaned nodes safely.
  for (const n of nodes) {
    if (!visited.has(n.id) && isDraftVisible(n.id)) {
      visit(n, 0, null, 0, 1);
    }
  }

  // Compact lane assignment with interval-based lane recycling:
  // Active path stays on lane 0; side branches claim the lowest non-overlapping lane >= 1
  // so finished branches free their lane for later forks instead of growing unboundedly.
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
      // Continue straight along the parent's side-branch spine.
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

  return {
    rows: ordered,
    maxLane: maxUsedLane,
    forkPointCount,
    foldedRerollDraftCount,
    totalRerollDraftCount,
    hasRootFork: (forkBranchCountByParent.get(null) ?? 0) >= 2,
  };
}
