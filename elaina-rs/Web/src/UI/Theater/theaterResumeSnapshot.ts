import {
  isTheaterNarratorSpeaker,
  resolveActiveBranchPersonaState,
  resolveActiveBranchUniversalState,
  type TheaterSession,
} from "../../Service/theaterApi";
import {
  formatRelativeTimeShort,
  formatSceneLabel,
  type StagePageEntry,
} from "./theaterReadingHelpers";

export interface TheaterResumeTurnSnippet {
  pageNumber: number;
  nodeId: string;
  userPrompt?: string;
  speaker?: string;
  excerpt: string;
}

export interface TheaterResumeSnapshot {
  hasContent: boolean;
  isHistoricalView: boolean;
  displayedPageNumber: number;
  totalPages: number;
  timeAgo: string;
  sceneLine: string | null;
  chronicleExcerpt: {
    title: string;
    tier: string;
    text: string;
  } | null;
  recentTurns: TheaterResumeTurnSnippet[];
  presentCharacters: string[];
  activeThreads: string[];
  sourceBadges: string[];
  hasNativeCardStatusBar: boolean;
}

export interface BuildTheaterResumeSnapshotOptions {
  isViewingHistory: boolean;
  hasNativeCardStatusBar?: boolean;
  universalStatusEnabled?: boolean;
  charName?: string | null;
  personaName?: string | null;
  chapterIndexEntries?: Array<{ pageIndex: number; preview?: string } | undefined>;
}

function clipText(raw: string, maxChars: number): string {
  const normalized = raw.replace(/\s+/g, " ").trim();
  if (normalized.length <= maxChars) return normalized;
  return `${normalized.slice(0, Math.max(1, maxChars - 1)).trimEnd()}…`;
}

function sanitizeFallbackProse(raw: string): string {
  if (!raw) return "";
  return raw
    .replace(/<(?:thinking|think|think_nya|cot|[a-z0-9_]+_cot)\b[^>]*>[\s\S]*?<\/(?:thinking|think|think_nya|cot|[a-z0-9_]+_cot)>/gi, " ")
    .replace(/<(?:UpdateVariable|GlobalUpdateVariable[a-z0-9_]*|JSONPatch)\b[^>]*>[\s\S]*?<\/(?:UpdateVariable|GlobalUpdateVariable[a-z0-9_]*|JSONPatch)>/gi, " ")
    .replace(/<(?:style|script)\b[^>]*>[\s\S]*?<\/(?:style|script)>/gi, " ")
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/<!--[\s\S]*?-->/g, " ")
    .replace(/@@ELAINA_(?:HTML|FOLD|BANNER)_BLOCK_\d+@@/g, " ")
    .replace(/<[^>]+>/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

function collectAncestorNodeIds(
  session: TheaterSession,
  stagePages: StagePageEntry[],
  boundedIndex: number,
  currentNodeId: string | null,
): Set<string> {
  const ids = new Set<string>();
  for (let i = 0; i <= boundedIndex; i++) {
    const id = stagePages[i]?.stageTurn?.id;
    if (id) ids.add(id);
  }
  const nodes = session.storyNodes ?? [];
  if (currentNodeId && nodes.length > 0) {
    const byId = new Map(nodes.map((n) => [n.id, n]));
    let cur: string | null | undefined = currentNodeId;
    const visited = new Set<string>();
    while (cur && !visited.has(cur)) {
      visited.add(cur);
      ids.add(cur);
      cur = byId.get(cur)?.parentId;
    }
  }
  return ids;
}

/**
 * Pure, zero-LLM, spoiler-safe narrative continuity snapshot strictly scoped to `0..activePageIndex`.
 *
 * Spoiler contract:
 * - When `opts.isViewingHistory === true`, NEVER reads session-head mutable fields
 *   (`activeSession.storySummary`, `activeSession.memoryTables`, or `activeSession.currentSceneTag`).
 * - Never emits raw `statData` / RPG bars / inventory dumps; narrative continuity only (<= 4 blocks).
 */
export function buildTheaterResumeSnapshot(
  activeSession: TheaterSession | null | undefined,
  stagePages: StagePageEntry[],
  activePageIndex: number,
  opts: BuildTheaterResumeSnapshotOptions,
): TheaterResumeSnapshot {
  const totalPages = stagePages.length;
  const isHistoricalView = Boolean(opts.isViewingHistory);
  const hasNativeCardStatusBar = Boolean(opts.hasNativeCardStatusBar);

  if (!activeSession || totalPages === 0) {
    return {
      hasContent: false,
      isHistoricalView,
      displayedPageNumber: 0,
      totalPages: 0,
      timeAgo: "",
      sceneLine: null,
      chronicleExcerpt: null,
      recentTurns: [],
      presentCharacters: [],
      activeThreads: [],
      sourceBadges: [],
      hasNativeCardStatusBar,
    };
  }

  const boundedIndex = Math.max(0, Math.min(activePageIndex, totalPages - 1));
  const currentPage = stagePages[boundedIndex] ?? null;
  const currentNodeId = currentPage?.stageTurn?.id ?? null;
  const currentStoryNode =
    currentNodeId && activeSession.storyNodes
      ? (activeSession.storyNodes.find((n) => n.id === currentNodeId) ?? null)
      : null;

  const ancestorIds = collectAncestorNodeIds(
    activeSession,
    stagePages,
    boundedIndex,
    currentNodeId,
  );
  const sourceBadges: string[] = [];

  // 1. Branch-scoped Universal State at currentNodeId (spoiler-safe parentId walk)
  const universalState = resolveActiveBranchUniversalState(activeSession, currentNodeId);
  let sceneLine: string | null = null;
  if (universalState?.scene) {
    const parts = [
      universalState.scene.timeLabel?.trim(),
      universalState.scene.currentLocationName?.trim(),
      universalState.scene.weatherLabel?.trim(),
      universalState.scene.atmosphere?.trim(),
    ].filter((v): v is string => Boolean(v && v.length > 0));
    const deduped = Array.from(new Set(parts));
    if (deduped.length > 0) {
      sceneLine = clipText(deduped.join(" · "), 120);
      sourceBadges.push("场景状态");
    }
  }

  // Fallback: latest beat.sceneDirective strictly within stagePages[0..boundedIndex]
  if (!sceneLine) {
    for (let i = boundedIndex; i >= 0; i--) {
      const beats = stagePages[i]?.stageTurn?.beats ?? [];
      for (let b = beats.length - 1; b >= 0; b--) {
        const directive = beats[b]?.sceneDirective;
        if (!directive) continue;
        const tag = directive.sceneTag?.trim();
        const lighting = directive.lighting?.trim();
        const parts: string[] = [];
        if (tag) {
          const label = formatSceneLabel(tag);
          if (label && label !== "旅途插画") parts.push(label);
        }
        if (lighting && !/^(?:neutral_indoor|default|none)$/i.test(lighting)) {
          parts.push(lighting.replace(/_/g, " "));
        }
        if (parts.length > 0) {
          sceneLine = clipText(parts.join(" · "), 100);
          sourceBadges.push("场景眉标");
          break;
        }
      }
      if (sceneLine) break;
    }
  }

  // Only allow session-head currentSceneTag when NOT viewing history
  if (!sceneLine && !isHistoricalView && activeSession.currentSceneTag?.trim()) {
    const label = formatSceneLabel(activeSession.currentSceneTag);
    if (label && label !== "旅途插画") {
      sceneLine = clipText(label, 80);
    }
  }

  // 2. Spoiler-safe Chronicles strictly with endChapter <= boundedIndex + 1 on ancestor path
  let chronicleExcerpt: TheaterResumeSnapshot["chronicleExcerpt"] = null;
  const eligibleChronicles = (activeSession.chronicles ?? [])
    .filter(
      (c) =>
        c.enabled &&
        c.endChapter <= boundedIndex + 1 &&
        Boolean(c.content?.trim()) &&
        (c.coveredNodeIds.length === 0 ||
          c.coveredNodeIds.every((id) => ancestorIds.has(id))),
    )
    .sort((a, b) => {
      if (b.endChapter !== a.endChapter) return b.endChapter - a.endChapter;
      // Prefer immediate small recap over grand summary when ending on the same chapter
      const rankA = a.tier === "small" ? 0 : 1;
      const rankB = b.tier === "small" ? 0 : 1;
      return rankA - rankB;
    });

  if (eligibleChronicles.length > 0) {
    const latest = eligibleChronicles[0];
    chronicleExcerpt = {
      title:
        latest.title?.trim() ||
        `第 ${latest.startChapter}–${latest.endChapter} 幕纪要`,
      tier: latest.tier,
      text: clipText(latest.content, 168),
    };
    sourceBadges.push(latest.tier === "grand" ? "总纪要" : "章节纪要");
  } else if (!isHistoricalView && activeSession.storySummary?.trim()) {
    // Session-head storySummary is strictly suppressed when isViewingHistory === true
    chronicleExcerpt = {
      title: "剧情手记",
      tier: "summary",
      text: clipText(activeSession.storySummary, 168),
    };
    sourceBadges.push("自由手记");
  }

  // 3. Last 1–2 prior turns strictly before activePageIndex (or page 0 cue if on opening page)
  const recentTurns: TheaterResumeTurnSnippet[] = [];
  const startTurnIdx = boundedIndex > 0 ? Math.max(0, boundedIndex - 2) : 0;
  const endTurnIdx = boundedIndex > 0 ? boundedIndex - 1 : 0;
  for (let i = startTurnIdx; i <= endTurnIdx; i++) {
    const page = stagePages[i];
    if (!page) continue;
    const cachedPreview = opts.chapterIndexEntries?.[i]?.preview?.trim();
    const fallbackText =
      cachedPreview && cachedPreview !== "（空白篇章）"
        ? cachedPreview
        : sanitizeFallbackProse(
            page.stageTurn.beats.map((b) => b.displayText).join(" ") ||
              page.stageTurn.rawOutput ||
              "",
          );
    const userPrompt = page.userPrompt?.trim()
      ? clipText(page.userPrompt, 58)
      : undefined;
    const excerpt = fallbackText ? clipText(fallbackText, 96) : "";
    if (!userPrompt && !excerpt) continue;
    const firstNonNarrator = page.stageTurn.beats.find(
      (b) => b.speakerId && !isTheaterNarratorSpeaker(b.speakerId),
    )?.speakerId;
    recentTurns.push({
      pageNumber: i + 1,
      nodeId: page.stageTurn.id,
      userPrompt,
      speaker: firstNonNarrator?.trim() || opts.charName?.trim() || undefined,
      excerpt: excerpt || "（无正文摘要）",
    });
  }
  if (recentTurns.length > 0) {
    sourceBadges.push("前序幕次");
  }

  // 4. Present cast + concise narrative continuity threads (zero raw statData / RPG bars)
  const presentCharacters: string[] = [];
  if (universalState?.characters?.length) {
    for (const ch of universalState.characters) {
      const name = ch.name?.trim();
      if (ch.present && name && !presentCharacters.includes(name)) {
        presentCharacters.push(name);
      }
      if (presentCharacters.length >= 5) break;
    }
  }
  if (presentCharacters.length === 0) {
    const windowStart = Math.max(0, boundedIndex - 2);
    for (let i = boundedIndex; i >= windowStart; i--) {
      for (const b of stagePages[i]?.stageTurn?.beats ?? []) {
        const sp = b.speakerId?.trim();
        if (sp && !isTheaterNarratorSpeaker(sp) && !presentCharacters.includes(sp)) {
          presentCharacters.push(sp);
        }
        if (presentCharacters.length >= 4) break;
      }
      if (presentCharacters.length >= 4) break;
    }
  }

  const activeThreads: string[] = [];
  const pushThread = (text: string) => {
    const clean = clipText(text, 84);
    if (!clean) return;
    if (activeThreads.length < 3 && !activeThreads.includes(clean)) {
      activeThreads.push(clean);
    }
  };

  if (universalState?.commitments?.length) {
    for (const c of universalState.commitments) {
      if (c.status !== "active" && c.status !== "postponed") continue;
      const title = c.title?.trim();
      if (!title) continue;
      const deadline = c.deadline?.trim();
      pushThread(
        `${c.status === "postponed" ? "[延期] " : ""}${title}${deadline ? ` · ${deadline}` : ""}`,
      );
      if (activeThreads.length >= 2) break;
    }
  }

  // Reuse at most 2 recentEvents when UniversalStatusBar is enabled (or available) without duplicating its 4-tab inspector
  if (universalState?.scene?.recentEvents?.length && activeThreads.length < 3) {
    const tailEvents = universalState.scene.recentEvents.slice(-2).reverse();
    for (const ev of tailEvents) {
      const sum = ev.summary?.trim();
      if (!sum) continue;
      pushThread(ev.locationName?.trim() ? `${ev.locationName.trim()}：${sum}` : sum);
      if (activeThreads.length >= 3) break;
    }
  }

  // Spoiler-safe persona dossier cues strictly scoped to currentNodeId ancestors
  if (activeThreads.length < 3 && currentNodeId) {
    const personaState = resolveActiveBranchPersonaState(activeSession, currentNodeId);
    const activeEntries = (personaState?.entries ?? []).filter(
      (e) => e.group === "pinned" || e.group === "active",
    );
    if (activeEntries.length > 0) {
      sourceBadges.push("角色意识");
      for (const entry of activeEntries) {
        const label = entry.title?.trim() || entry.outputKey?.trim();
        const body = clipText(entry.content ?? "", 56);
        if (label && body) {
          pushThread(`${label}：${body}`);
        } else if (body) {
          pushThread(body);
        }
        if (activeThreads.length >= 3) break;
      }
    }
  }

  const timeAgo = formatRelativeTimeShort(
    currentStoryNode?.createdAt ?? currentPage?.stageTurn?.createdAt,
  );

  const hasContent = Boolean(
    sceneLine ||
      chronicleExcerpt ||
      recentTurns.length > 0 ||
      presentCharacters.length > 0 ||
      activeThreads.length > 0,
  );

  return {
    hasContent,
    isHistoricalView,
    displayedPageNumber: boundedIndex + 1,
    totalPages,
    timeAgo,
    sceneLine,
    chronicleExcerpt,
    recentTurns,
    presentCharacters,
    activeThreads,
    sourceBadges: Array.from(new Set(sourceBadges)),
    hasNativeCardStatusBar,
  };
}
