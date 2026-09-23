export type SpeechPlaybackPhase =
  | "idle"
  | "synthesizing"
  | "buffering"
  | "playing"
  | "revealing"
  | "stopping"
  | "completed"
  | "failed";

export type SpeechPlaybackEvent =
  | "reset"
  | "synthesis_started"
  | "audio_buffering"
  | "audio_started"
  | "reveal_started"
  | "stop_requested"
  | "playback_completed"
  | "playback_stopped"
  | "playback_failed";

const isTerminalPhase = (phase: SpeechPlaybackPhase) =>
  phase === "completed" || phase === "failed";

export const transitionSpeechPlaybackPhase = (
  phase: SpeechPlaybackPhase,
  event: SpeechPlaybackEvent,
): SpeechPlaybackPhase => {
  if (event === "reset") return "idle";
  if (event === "synthesis_started") return "synthesizing";
  if (event === "audio_buffering") return "buffering";

  if (isTerminalPhase(phase)) return phase;

  switch (event) {
    case "audio_started":
      return "playing";
    case "reveal_started":
      return "revealing";
    case "stop_requested":
      return phase === "idle" ? phase : "stopping";
    case "playback_completed":
    case "playback_stopped":
      return "completed";
    case "playback_failed":
      return "failed";
    default:
      return phase;
  }
};

export interface IncrementalSpeechBatchState {
  finalized: boolean;
  pendingSegments: number;
  playbackStarted: boolean;
  segmentPlaying: boolean;
}

export type IncrementalSpeechBatchEvent =
  | "segment_queued"
  | "playback_started"
  | "playback_buffering"
  | "segment_settled"
  | "committed";

export type IncrementalSpeechVisibleStatus =
  | "synthesizing"
  | "speaking"
  | "ready";

export const createIncrementalSpeechBatchState = (): IncrementalSpeechBatchState => ({
  finalized: false,
  pendingSegments: 0,
  playbackStarted: false,
  segmentPlaying: false,
});

export const transitionIncrementalSpeechBatch = (
  state: IncrementalSpeechBatchState,
  event: IncrementalSpeechBatchEvent,
): IncrementalSpeechBatchState => {
  switch (event) {
    case "segment_queued":
      return { ...state, pendingSegments: state.pendingSegments + 1 };
    case "playback_started":
      return { ...state, playbackStarted: true, segmentPlaying: true };
    case "playback_buffering":
      return { ...state, segmentPlaying: false };
    case "segment_settled":
      return { ...state, pendingSegments: Math.max(0, state.pendingSegments - 1), segmentPlaying: false };
    case "committed":
      return { ...state, finalized: true };
  }
};

export const incrementalSpeechVisibleStatus = (
  state: IncrementalSpeechBatchState,
): IncrementalSpeechVisibleStatus => {
  if (state.finalized && state.pendingSegments === 0) return "ready";
  if (state.segmentPlaying) return "speaking";
  return "synthesizing";
};

export interface OrderedSpeechSegmentState<T> {
  nextSequence: number;
  buffered: Map<number, T>;
}

export const createOrderedSpeechSegmentState = <T>(): OrderedSpeechSegmentState<T> => ({
  nextSequence: 1,
  buffered: new Map(),
});

export const enqueueOrderedSpeechSegment = <T>(
  state: OrderedSpeechSegmentState<T>,
  sequence: number,
  segment: T,
): T[] => {
  if (!Number.isSafeInteger(sequence) || sequence < state.nextSequence || state.buffered.has(sequence)) {
    return [];
  }
  state.buffered.set(sequence, segment);
  const ready: T[] = [];
  while (state.buffered.has(state.nextSequence)) {
    ready.push(state.buffered.get(state.nextSequence)!);
    state.buffered.delete(state.nextSequence);
    state.nextSequence += 1;
  }
  return ready;
};
