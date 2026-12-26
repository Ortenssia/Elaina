import { useCallback, useSyncExternalStore } from "react";
import type { TheaterStageBeat, TheaterTurn } from "../../../Service/theaterApi";

export interface TheaterStreamSnapshot {
  sessionId: string | null;
  active: boolean;
  turnId: string | null;
  speakerId: string;
  displayText: string;
  thinkingText: string;
  beats: TheaterStageBeat[];
  suggestedActions: string[];
  createdAt: string;
  revision: number;
}

const EMPTY_SNAPSHOT: TheaterStreamSnapshot = {
  sessionId: null,
  active: false,
  turnId: null,
  speakerId: "旁白",
  displayText: "",
  thinkingText: "",
  beats: [],
  suggestedActions: [],
  createdAt: "",
  revision: 0,
};

const DEFAULT_SESSION_KEY = "__default__";
const MAX_SCOPED_SESSIONS = 16;

let activeSessionId: string | null = null;
const snapshotsBySession = new Map<string, TheaterStreamSnapshot>();
const listeners = new Set<() => void>();

function resolveKey(sessionId?: string | null): string {
  const resolved = sessionId !== undefined ? sessionId : activeSessionId;
  return resolved && resolved.trim().length > 0 ? resolved : DEFAULT_SESSION_KEY;
}

function keyToSessionId(key: string): string | null {
  return key === DEFAULT_SESSION_KEY ? null : key;
}

function getBucketSnapshot(key: string): TheaterStreamSnapshot {
  return snapshotsBySession.get(key) ?? EMPTY_SNAPSHOT;
}

function setBucketSnapshot(key: string, next: TheaterStreamSnapshot): void {
  if (snapshotsBySession.has(key)) {
    snapshotsBySession.delete(key);
  } else if (snapshotsBySession.size >= MAX_SCOPED_SESSIONS) {
    const activeKey = resolveKey();
    for (const oldestKey of snapshotsBySession.keys()) {
      if (oldestKey !== activeKey) {
        snapshotsBySession.delete(oldestKey);
        break;
      }
    }
  }
  snapshotsBySession.set(key, next);
}

function emit(): void {
  for (const listener of listeners) {
    try {
      listener();
    } catch {
      // ignore subscriber errors
    }
  }
}

export const theaterStreamStore = {
  getActiveSessionId(): string | null {
    return activeSessionId;
  },

  setActiveSession(sessionId: string | null): void {
    const normalized = sessionId && sessionId.trim().length > 0 ? sessionId : null;
    if (normalized === activeSessionId) return;
    const prevSnapshot = getBucketSnapshot(resolveKey());
    activeSessionId = normalized;
    const nextSnapshot = getBucketSnapshot(resolveKey());
    if (prevSnapshot !== nextSnapshot) {
      emit();
    }
  },

  getSnapshot(sessionId?: string | null): TheaterStreamSnapshot {
    return getBucketSnapshot(resolveKey(sessionId));
  },

  subscribe(listener: () => void): () => void {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  },

  reset(sessionId?: string | null): void {
    if (sessionId === "*") {
      if (snapshotsBySession.size === 0) return;
      snapshotsBySession.clear();
      emit();
      return;
    }
    const key = resolveKey(sessionId);
    const current = snapshotsBySession.get(key);
    if (!current || (!current.active && !current.displayText && !current.thinkingText)) {
      snapshotsBySession.delete(key);
      return;
    }
    snapshotsBySession.delete(key);
    emit();
  },

  start(params: {
    sessionId?: string | null;
    turnId: string;
    continued?: boolean;
    speakerId?: string;
    existingTurn?: TheaterTurn | null;
  }): void {
    const key = resolveKey(params.sessionId);
    const current = getBucketSnapshot(key);
    const existingDisplay =
      params.continued && params.existingTurn
        ? params.existingTurn.beats.map((b) => b.displayText).join("\n\n")
        : params.continued
          ? current.displayText
          : "";
    const existingThinking =
      params.continued && params.existingTurn?.thinkingText
        ? params.existingTurn.thinkingText
        : params.continued
          ? current.thinkingText
          : "";
    const existingBeats =
      params.continued && params.existingTurn
        ? params.existingTurn.beats
        : params.continued
          ? current.beats
          : [];
    setBucketSnapshot(key, {
      sessionId: keyToSessionId(key),
      active: true,
      turnId: params.turnId,
      speakerId: params.speakerId || existingBeats[0]?.speakerId || "旁白",
      displayText: existingDisplay,
      thinkingText: existingThinking,
      beats: existingBeats,
      suggestedActions: [],
      createdAt: new Date().toISOString(),
      revision: current.revision + 1,
    });
    emit();
  },

  seedFromTurn(turn: TheaterTurn, sessionId?: string | null): void {
    const key = resolveKey(sessionId);
    const current = getBucketSnapshot(key);
    const displayText = turn.beats.map((b) => b.displayText).join("\n\n");
    setBucketSnapshot(key, {
      sessionId: keyToSessionId(key),
      active: true,
      turnId: turn.id,
      speakerId: turn.beats[0]?.speakerId || "旁白",
      displayText,
      thinkingText: turn.thinkingText ?? "",
      beats: turn.beats,
      suggestedActions: turn.suggestedActions ?? [],
      createdAt: turn.createdAt ?? new Date().toISOString(),
      revision: current.revision + 1,
    });
    emit();
  },

  updateProse(params: {
    sessionId?: string | null;
    turnId?: string;
    speakerId?: string;
    displayText: string;
    thinkingText: string | null;
  }): void {
    const key = resolveKey(params.sessionId);
    const current = getBucketSnapshot(key);
    const turnId = params.turnId ?? current.turnId ?? "streaming_turn";
    const speakerId = params.speakerId ?? current.speakerId ?? "旁白";
    const nextThinking = params.thinkingText ?? current.thinkingText;
    const liveBeat: TheaterStageBeat | null = params.displayText
      ? {
          schemaId: "elaina.stage_beat.v1",
          sequence: 1,
          surface: "theater",
          speakerId,
          displayText: params.displayText,
          speechText: "",
          speechLanguage: "zh",
          emotion: "gentle",
          motion: "none",
          pauseAfterMs: 0,
          camera: "focus_speaker",
          finalBeat: false,
        }
      : null;

    setBucketSnapshot(key, {
      ...current,
      sessionId: keyToSessionId(key),
      active: true,
      turnId,
      speakerId,
      displayText: params.displayText,
      thinkingText: nextThinking,
      beats: liveBeat ? [liveBeat] : current.beats,
      createdAt: current.createdAt || new Date().toISOString(),
      revision: current.revision + 1,
    });
    emit();
  },

  upsertBeat(turnId: string, incomingBeat: TheaterStageBeat, sessionId?: string | null): void {
    const key = resolveKey(sessionId);
    const current = getBucketSnapshot(key);
    const prevBeats = current.beats;
    const existingIdx = prevBeats.findIndex((b) => b.sequence === incomingBeat.sequence);
    const nextBeats =
      existingIdx >= 0
        ? prevBeats.map((b, idx) => (idx === existingIdx ? incomingBeat : b))
        : [...prevBeats, incomingBeat];
    setBucketSnapshot(key, {
      ...current,
      sessionId: keyToSessionId(key),
      active: true,
      turnId: turnId || current.turnId || "streaming_turn",
      speakerId: incomingBeat.speakerId || current.speakerId,
      displayText: nextBeats.map((b) => b.displayText).join("\n\n"),
      beats: nextBeats,
      createdAt: current.createdAt || new Date().toISOString(),
      revision: current.revision + 1,
    });
    emit();
  },

  setSuggestedActions(suggestedActions: string[], sessionId?: string | null): void {
    const key = resolveKey(sessionId);
    const current = getBucketSnapshot(key);
    setBucketSnapshot(key, {
      ...current,
      sessionId: keyToSessionId(key),
      suggestedActions,
      revision: current.revision + 1,
    });
    emit();
  },
};

export function useTheaterStreamSnapshot(sessionId?: string | null): TheaterStreamSnapshot {
  const getSnapshot = useCallback(
    () => theaterStreamStore.getSnapshot(sessionId),
    [sessionId],
  );
  return useSyncExternalStore(theaterStreamStore.subscribe, getSnapshot, getSnapshot);
}
