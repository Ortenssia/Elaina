import { useEffect, useRef } from "react";
import { commandBus } from "./commandBus";
import { listenObjectEvents, type ObjectEventEnvelope } from "./eventBus";
import {
  readAudioSurfaceOwner,
  readRoleplayAudioGrant,
  subscribeAudioSurfaceOwner,
  subscribeRoleplayAudioGrant,
} from "./audioSurfaceLease";
import {
  createOrderedSpeechSegmentState,
  enqueueOrderedSpeechSegment,
  type OrderedSpeechSegmentState,
} from "./speechPlaybackLifecycle";
import {
  takeRoleplayAudioSegment,
  type RoleplayAudioSegment,
} from "./roleplayAudioEvents";
import type { useCompanionAudio } from "./useCompanionAudio";

interface RoleplayPlaybackTracker {
  grantToken: string;
  sessionId: string;
  turnId: string;
  speechId: string;
  ordered: OrderedSpeechSegmentState<RoleplayAudioSegment>;
  playedEventIds: Set<string>;
}

const isCanonicalRouteId = (value: unknown): value is string => (
  typeof value === "string"
  && value === value.trim()
  && /^[A-Za-z0-9._:-]{1,128}$/.test(value)
);

interface StardustAudioBridgeOptions {
  audio: Pick<ReturnType<typeof useCompanionAudio>, "playWav" | "stopAudio">;
  roleplaySurfaceOpen: boolean;
  roleplaySurfaceResolved: boolean;
  showSystemNotice: (text: string, durationMs?: number) => void;
}

/** Stardust owns RP audio routing; the shell supplies the single leased sink. */
export const useStardustAudioBridge = ({
  audio,
  roleplaySurfaceOpen,
  roleplaySurfaceResolved,
  showSystemNotice,
}: StardustAudioBridgeOptions) => {
  const noticeRef = useRef(showSystemNotice);
  noticeRef.current = showSystemNotice;
  const roleplayPlaybackRef = useRef<RoleplayPlaybackTracker | null>(null);
  const roleplaySurfaceOpenRef = useRef(roleplaySurfaceOpen);
  const roleplaySurfaceResolvedRef = useRef(roleplaySurfaceResolved);
  const roleplaySurfaceOpenedAtRef = useRef(roleplaySurfaceOpen ? Date.now() : 0);
  const previousRoleplaySurfaceResolved = roleplaySurfaceResolvedRef.current;
  if (roleplaySurfaceOpenRef.current !== roleplaySurfaceOpen) {
    roleplaySurfaceOpenRef.current = roleplaySurfaceOpen;
    roleplaySurfaceOpenedAtRef.current = roleplaySurfaceOpen
      ? (previousRoleplaySurfaceResolved ? Date.now() : 0)
      : 0;
  }
  roleplaySurfaceResolvedRef.current = roleplaySurfaceResolved;

  useEffect(() => subscribeAudioSurfaceOwner((owner) => {
    if (owner === "roleplay") return;
    const active = roleplayPlaybackRef.current;
    roleplayPlaybackRef.current = null;
    if (active) void commandBus.cancelSpeech(active.speechId, active.turnId);
    audio.stopAudio("window_change", "roleplay");
  }), [audio.stopAudio]);

  useEffect(() => subscribeRoleplayAudioGrant((grant) => {
    const active = roleplayPlaybackRef.current;
    if (!active) return;
    if (
      grant?.token === active.grantToken
      && grant.sessionId === active.sessionId
      && grant.turnId === active.turnId
    ) {
      return;
    }
    roleplayPlaybackRef.current = null;
    void commandBus.cancelSpeech(active.speechId, active.turnId);
    audio.stopAudio("window_change", "roleplay");
  }), [audio.stopAudio]);

  useEffect(() => {
    if (!roleplaySurfaceResolved || roleplaySurfaceOpen) return;
    const active = roleplayPlaybackRef.current;
    roleplayPlaybackRef.current = null;
    if (active) void commandBus.cancelSpeech(active.speechId, active.turnId);
    audio.stopAudio("window_change", "roleplay");
  }, [audio.stopAudio, roleplaySurfaceOpen, roleplaySurfaceResolved]);

  const handleRoleplayAudioEvent = (event: ObjectEventEnvelope) => {
    const payload = event.payload ?? {};
    if (event.source !== "engine.multimodal" || payload.surface_mode !== "roleplay") {
      return false;
    }

    const sessionId = payload.session_id;
    const turnId = payload.turn_id;
    const speechId = event.correlation_id;
    const isSpeechLifecycle = payload.capability_id === "capability.speech_synthesis";
    if (event.status === "started" && isSpeechLifecycle) {
      const grant = readRoleplayAudioGrant();
      if (
        !isCanonicalRouteId(sessionId)
        || !isCanonicalRouteId(turnId)
        || !isCanonicalRouteId(speechId)
        || payload.standalone !== false
        || (roleplaySurfaceResolvedRef.current && !roleplaySurfaceOpenRef.current)
        || grant?.sessionId !== sessionId
        || grant.turnId !== turnId
        || grant.issuedAt < roleplaySurfaceOpenedAtRef.current
      ) {
        if (isCanonicalRouteId(speechId) && isCanonicalRouteId(turnId)) {
          void commandBus.cancelSpeech(speechId, turnId);
        }
        return true;
      }
      if (readAudioSurfaceOwner() !== "roleplay") {
        void commandBus.cancelSpeech(speechId, turnId);
        return true;
      }
      const previous = roleplayPlaybackRef.current;
      if (previous && previous.speechId !== speechId) {
        void commandBus.cancelSpeech(previous.speechId, previous.turnId);
      }
      audio.stopAudio("replacement", "roleplay");
      roleplayPlaybackRef.current = {
        grantToken: grant.token,
        sessionId,
        turnId,
        speechId,
        ordered: createOrderedSpeechSegmentState(),
        playedEventIds: new Set(),
      };
      return true;
    }

    const active = roleplayPlaybackRef.current;
    if (!active) return true;
    const grant = readRoleplayAudioGrant();
    if (
      readAudioSurfaceOwner() !== "roleplay"
      || grant?.token !== active.grantToken
      || grant.sessionId !== active.sessionId
      || grant.turnId !== active.turnId
    ) {
      roleplayPlaybackRef.current = null;
      void commandBus.cancelSpeech(active.speechId, active.turnId);
      audio.stopAudio("window_change", "roleplay");
      return true;
    }

    const segment = takeRoleplayAudioSegment(
      event,
      active,
      active.playedEventIds,
    );
    if (segment) {
      const ready = enqueueOrderedSpeechSegment(active.ordered, segment.sequence, segment);
      for (const queued of ready) {
        audio.playWav(queued.wavPath, {
          surface: "roleplay",
          sessionId: active.sessionId,
          roleplayGrantToken: active.grantToken,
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
      roleplayPlaybackRef.current = null;
      if (event.status === "failed" || event.status === "cancelled") {
        audio.stopAudio("speech_cancelled", "roleplay");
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
      if (!disposed) handleRoleplayAudioEvent(event);
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlisten = cleanup;
    }).catch((error) => {
      if (!disposed) console.warn("Failed to wire Stardust audio bridge:", error);
    });
    return () => {
      disposed = true;
      unlisten?.();
      const active = roleplayPlaybackRef.current;
      roleplayPlaybackRef.current = null;
      if (active) void commandBus.cancelSpeech(active.speechId, active.turnId);
      audio.stopAudio("window_change", "roleplay");
    };
  }, [audio.playWav, audio.stopAudio]);
};
