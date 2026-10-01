import { useEffect, useRef } from "react";
import { commandBus } from "./commandBus";
import { listenObjectEvents, type ObjectEventEnvelope } from "./eventBus";
import {
  readAudioSurfaceOwner,
  readStardustAudioGrant,
  subscribeAudioSurfaceOwner,
  subscribeStardustAudioGrant,
} from "./audioSurfaceLease";
import {
  createOrderedSpeechSegmentState,
  enqueueOrderedSpeechSegment,
  type OrderedSpeechSegmentState,
} from "./speechPlaybackLifecycle";
import {
  takeStardustAudioSegment,
  type StardustAudioSegment,
} from "./stardustAudioEvents";
import type { useCompanionAudio } from "./useCompanionAudio";

interface StardustPlaybackTracker {
  grantToken: string;
  sessionId: string;
  turnId: string;
  speechId: string;
  ordered: OrderedSpeechSegmentState<StardustAudioSegment>;
  playedEventIds: Set<string>;
}

const isCanonicalRouteId = (value: unknown): value is string => (
  typeof value === "string"
  && value === value.trim()
  && /^[A-Za-z0-9._:-]{1,128}$/.test(value)
);

interface StardustAudioBridgeOptions {
  audio: Pick<ReturnType<typeof useCompanionAudio>, "playWav" | "stopAudio">;
  stardustSurfaceOpen: boolean;
  stardustSurfaceResolved: boolean;
  showSystemNotice: (text: string, durationMs?: number) => void;
}

/** Stardust owns Stardust audio routing; the shell supplies the single leased sink. */
export const useStardustAudioBridge = ({
  audio,
  stardustSurfaceOpen,
  stardustSurfaceResolved,
  showSystemNotice,
}: StardustAudioBridgeOptions) => {
  const noticeRef = useRef(showSystemNotice);
  noticeRef.current = showSystemNotice;
  const stardustPlaybackRef = useRef<StardustPlaybackTracker | null>(null);
  const stardustSurfaceOpenRef = useRef(stardustSurfaceOpen);
  const stardustSurfaceResolvedRef = useRef(stardustSurfaceResolved);
  const stardustSurfaceOpenedAtRef = useRef(stardustSurfaceOpen ? Date.now() : 0);
  const previousStardustSurfaceResolved = stardustSurfaceResolvedRef.current;
  if (stardustSurfaceOpenRef.current !== stardustSurfaceOpen) {
    stardustSurfaceOpenRef.current = stardustSurfaceOpen;
    stardustSurfaceOpenedAtRef.current = stardustSurfaceOpen
      ? (previousStardustSurfaceResolved ? Date.now() : 0)
      : 0;
  }
  stardustSurfaceResolvedRef.current = stardustSurfaceResolved;

  useEffect(() => subscribeAudioSurfaceOwner((owner) => {
    if (owner === "stardust") return;
    const active = stardustPlaybackRef.current;
    stardustPlaybackRef.current = null;
    if (active) void commandBus.cancelSpeech(active.speechId, active.turnId);
    audio.stopAudio("window_change", "stardust");
  }), [audio.stopAudio]);

  useEffect(() => subscribeStardustAudioGrant((grant) => {
    const active = stardustPlaybackRef.current;
    if (!active) return;
    if (
      grant?.token === active.grantToken
      && grant.sessionId === active.sessionId
      && grant.turnId === active.turnId
    ) {
      return;
    }
    stardustPlaybackRef.current = null;
    void commandBus.cancelSpeech(active.speechId, active.turnId);
    audio.stopAudio("window_change", "stardust");
  }), [audio.stopAudio]);

  useEffect(() => {
    if (!stardustSurfaceResolved || stardustSurfaceOpen) return;
    const active = stardustPlaybackRef.current;
    stardustPlaybackRef.current = null;
    if (active) void commandBus.cancelSpeech(active.speechId, active.turnId);
    audio.stopAudio("window_change", "stardust");
  }, [audio.stopAudio, stardustSurfaceOpen, stardustSurfaceResolved]);

  const handleStardustAudioEvent = (event: ObjectEventEnvelope) => {
    const payload = event.payload ?? {};
    if (event.source !== "engine.multimodal" || payload.surface_mode !== "stardust"
      || payload.owner !== "stardust" || payload.subsystem !== "conversation") {
      return false;
    }

    const sessionId = payload.session_id;
    const turnId = payload.turn_id;
    const speechId = event.correlation_id;
    const isSpeechLifecycle = payload.capability_id === "capability.speech_synthesis";
    if (event.status === "started" && isSpeechLifecycle) {
      const grant = readStardustAudioGrant();
      if (
        !isCanonicalRouteId(sessionId)
        || !isCanonicalRouteId(turnId)
        || !isCanonicalRouteId(speechId)
        || payload.standalone !== false
        || (stardustSurfaceResolvedRef.current && !stardustSurfaceOpenRef.current)
        || grant?.sessionId !== sessionId
        || grant.turnId !== turnId
        || grant.issuedAt < stardustSurfaceOpenedAtRef.current
      ) {
        if (isCanonicalRouteId(speechId) && isCanonicalRouteId(turnId)) {
          void commandBus.cancelSpeech(speechId, turnId);
        }
        return true;
      }
      if (readAudioSurfaceOwner() !== "stardust") {
        void commandBus.cancelSpeech(speechId, turnId);
        return true;
      }
      const previous = stardustPlaybackRef.current;
      if (previous && previous.speechId !== speechId) {
        void commandBus.cancelSpeech(previous.speechId, previous.turnId);
      }
      audio.stopAudio("replacement", "stardust");
      stardustPlaybackRef.current = {
        grantToken: grant.token,
        sessionId,
        turnId,
        speechId,
        ordered: createOrderedSpeechSegmentState(),
        playedEventIds: new Set(),
      };
      return true;
    }

    const active = stardustPlaybackRef.current;
    if (!active) return true;
    const grant = readStardustAudioGrant();
    if (
      readAudioSurfaceOwner() !== "stardust"
      || grant?.token !== active.grantToken
      || grant.sessionId !== active.sessionId
      || grant.turnId !== active.turnId
    ) {
      stardustPlaybackRef.current = null;
      void commandBus.cancelSpeech(active.speechId, active.turnId);
      audio.stopAudio("window_change", "stardust");
      return true;
    }

    const segment = takeStardustAudioSegment(
      event,
      active,
      active.playedEventIds,
    );
    if (segment) {
      const ready = enqueueOrderedSpeechSegment(active.ordered, segment.sequence, segment);
      for (const queued of ready) {
        audio.playWav(queued.wavPath, {
          surface: "stardust",
          sessionId: active.sessionId,
          stardustGrantToken: active.grantToken,
          speechId: queued.speechId,
          turnId: active.turnId,
          pauseAfterMs: queued.pauseAfterMs,
        });
      }
      return true;
    }

    const exactTerminal = isSpeechLifecycle
      && event.correlation_id === active.speechId
      && payload.session_id === active.sessionId
      && payload.turn_id === active.turnId
      && payload.standalone === false
      && (event.status === "finished" || event.status === "failed" || event.status === "cancelled");
    if (exactTerminal) {
      stardustPlaybackRef.current = null;
      if (event.status === "failed" || event.status === "cancelled") {
        audio.stopAudio("speech_cancelled", "stardust");
        if (event.status === "failed") {
          noticeRef.current("星屑之忆：篇章语音合成失败，文字内容已保留。", 6000);
        }
      }
    }
    return true;
  };

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listenObjectEvents((event) => {
      if (!disposed) handleStardustAudioEvent(event);
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlisten = cleanup;
    }).catch((error) => {
      if (!disposed) console.warn("Failed to wire Stardust audio bridge:", error);
    });
    return () => {
      disposed = true;
      unlisten?.();
      const active = stardustPlaybackRef.current;
      stardustPlaybackRef.current = null;
      if (active) void commandBus.cancelSpeech(active.speechId, active.turnId);
      audio.stopAudio("window_change", "stardust");
    };
  }, [audio.playWav, audio.stopAudio]);
};
