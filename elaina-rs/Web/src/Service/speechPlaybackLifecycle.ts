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

