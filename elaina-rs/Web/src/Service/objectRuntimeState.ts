import { parseCompanionBeatEvent, type ParsedCompanionBeatEvent } from "./companionBeatEvents.ts";
import type { ObjectEventEnvelope } from "./objectEvents.ts";
import {
  objectEventStatus,
  isObjectOperationStarted,
  isObjectOperationTerminal,
  objectEventMessage,
  objectCapabilityOperationId,
  objectOperationId,
  objectOperationRole,
  type ObjectOperationRole,
} from "./objectEvents.ts";
import { getCapabilityLabel } from "./capabilityLabels.ts";

export interface ObjectRuntimeState {
  activeDialogueOperationIds: Set<string>;
  activeMediaOperationIds: Set<string>;
  activeSpeechOperationIds: Set<string>;
  activeSpeechRoutes: Map<
    string,
    { turnId?: string; sessionId: string; standalone: boolean }
  >;
  activeCapabilityOps: Set<string>; // operation IDs for in-flight capabilities
  renderObjects: Map<string, Record<string, unknown>>;
}

type ObjectRuntimeEventPhase =
  | "started"
  | "delta"
  | "finished"
  | "failed"
  | "cancelled"
  | "ignored";

export interface ObjectRuntimeEffect {
  operationId: string;
  role: ObjectOperationRole;
  phase: ObjectRuntimeEventPhase;
  submissionLocked?: boolean;
  mediaBusy?: boolean;
  renderObjectId?: string;
  statusText?: string;
  resetThinkingStatus?: boolean;
  message?: string;
  dialogueBeginMood?: string;
  zhText?: string;
  jaText?: string;
  enText?: string;
  companionBeat?: ParsedCompanionBeatEvent;
  cameraCue?: "center" | "focus_speaker" | "close_up" | "wide" | "shake";
  action?: string;
  mood?: string;
  intimacy?: number | null;
  streamFinished?: boolean;
  ttsWavPath?: string;
  /** Incremental segment synthesis — first segment triggers text reveal. */
  ttsSegmentWavPath?: string;
  ttsSegmentId?: number;
  ttsSegmentSequence?: number;
  ttsSegmentDurationMs?: number;
  ttsSegmentPauseAfterMs?: number;
  ttsIncrementalStarted?: boolean;
  ttsIncrementalCommitted?: boolean;
  ttsIncrementalDisplayText?: string;
  turnId?: string;
  voiceLanguage?: string;
  visionSummary?: string;
  visionFollowUpKind?: string;
  visionCapturePath?: string;
  asrText?: string;
  capabilityEvent?: {
    phase: "started" | "finished" | "failed" | "cancelled";
    capabilityId: string;
    label: string;
    emoji: string;
  };
  clearAllCapabilityBubbles?: boolean;
}

export const createObjectRuntimeState = (): ObjectRuntimeState => ({
  activeDialogueOperationIds: new Set(),
  activeMediaOperationIds: new Set(),
  activeSpeechOperationIds: new Set(),
  activeSpeechRoutes: new Map(),
  activeCapabilityOps: new Set(),
  renderObjects: new Map(),
});

export const applyObjectRuntimeEvent = (
  state: ObjectRuntimeState,
  event: ObjectEventEnvelope,
  expectedSessionId: string,
): ObjectRuntimeEffect => {
  const role = objectOperationRole(event);
  const operationId =
    role === "agent" ? objectCapabilityOperationId(event) : objectOperationId(event);
  const payload = event.payload ?? {};
  const eventName = typeof payload.event === "string" ? payload.event : "";
  if (role === "dialogue") {
    if (
      payload.surface_mode !== "companion"
      || payload.session_id !== expectedSessionId
    ) {
      return { operationId, role, phase: "ignored" };
    }
  }
  if (role === "speech") {
    const routedTurnId = typeof payload.turn_id === "string" ? payload.turn_id.trim() : "";
    const routedSessionId = typeof payload.session_id === "string" ? payload.session_id.trim() : "";
    if (
      payload.surface_mode !== "companion"
      || routedSessionId !== expectedSessionId
    ) {
      return { operationId, role, phase: "ignored" };
    }
    const activeRoute = state.activeSpeechRoutes.get(operationId);
    if (activeRoute) {
      if (
        activeRoute.turnId !== (routedTurnId || undefined)
        || activeRoute.sessionId !== routedSessionId
        || (typeof payload.standalone === "boolean"
          && activeRoute.standalone !== payload.standalone)
      ) {
        return { operationId, role, phase: "ignored" };
      }
    } else if (isObjectOperationStarted(event)) {
      if (typeof payload.standalone !== "boolean") {
        return { operationId, role, phase: "ignored" };
      }
      if (payload.standalone ? Boolean(routedTurnId) : !routedTurnId) {
        return { operationId, role, phase: "ignored" };
      }
      state.activeSpeechRoutes.set(operationId, {
        ...(routedTurnId ? { turnId: routedTurnId } : {}),
        sessionId: routedSessionId,
        standalone: payload.standalone,
      });
    } else {
      return { operationId, role, phase: "ignored" };
    }
  }

  if (isObjectOperationStarted(event)) {
    if (role === "dialogue") {
      state.activeDialogueOperationIds.add(operationId);
      return {
        operationId,
        role,
        phase: "started",
        submissionLocked: true,
        statusText: "thinking",
      };
    }
    if (role === "media") {
      state.activeMediaOperationIds.add(operationId);
      return {
        operationId,
        role,
        phase: "started",
        mediaBusy: true,
        statusText: "thinking",
      };
    }
    if (role === "speech") {
      state.activeSpeechOperationIds.add(operationId);
      const turnId = typeof payload.turn_id === "string" ? payload.turn_id : undefined;
      const voiceLanguage = typeof payload.voice_language === "string" ? payload.voice_language : undefined;
      return { operationId, role, phase: "started", statusText: "synthesizing", turnId, voiceLanguage };
    }
    if (role === "agent") {
      const capabilityId = typeof payload.capability_id === "string" ? payload.capability_id : "";
      const labelInfo = getCapabilityLabel(capabilityId);
      if (labelInfo && capabilityId) {
        state.activeCapabilityOps.add(operationId);
        return {
          operationId,
          role,
          phase: "started",
          capabilityEvent: {
            phase: "started",
            capabilityId,
            label: labelInfo.label,
            emoji: labelInfo.emoji,
          },
        };
      }
    }
  }

  if (objectEventStatus(event) === "delta") {
    if (role === "dialogue") {
      if (eventName === "zh_token") {
        const text = typeof payload.text === "string" ? payload.text : "";
        if (text === "思考中...") {
          return { operationId, role, phase: "delta", dialogueBeginMood: "Normal" };
        }
        return { operationId, role, phase: "delta", zhText: text, statusText: "responding" };
      }
      if (eventName === "ja_sentence") {
        const text = typeof payload.text === "string" ? payload.text : "";
        return { operationId, role, phase: "delta", jaText: text, statusText: "responding" };
      }
      if (eventName === "en_token") {
        const text = typeof payload.text === "string" ? payload.text : "";
        return { operationId, role, phase: "delta", enText: text, statusText: "responding" };
      }
      if (eventName === "companion_beat") {
        const parsed = parseCompanionBeatEvent(event);
        if (!parsed) {
          return { operationId, role, phase: "ignored" };
        }
        const { beat } = parsed;
        return {
          operationId,
          role,
          phase: "delta",
          companionBeat: parsed,
          zhText: beat.spokenZh,
          jaText: beat.speechLanguage === "ja" && beat.speech.trim() ? beat.speech : undefined,
          enText: beat.speechLanguage === "en" && beat.speech.trim() ? beat.speech : undefined,
          mood: beat.emotion,
          action: beat.motion,
          ...(beat.camera ? { cameraCue: beat.camera } : {}),
          statusText: "responding",
        };
      }
      if (eventName === "action_changed") {
        const action = typeof payload.action === "string" ? payload.action : "none";
        return { operationId, role, phase: "delta", action };
      }
      if (eventName === "mood_changed") {
        const mood = typeof payload.mood === "string" ? payload.mood : "Normal";
        const intimacy = typeof payload.intimacy === "number" ? payload.intimacy : null;
        return { operationId, role, phase: "delta", mood, intimacy };
      }
      if (eventName === "stream_finished") {
        return { operationId, role, phase: "delta", streamFinished: true };
      }
      if (eventName === "asr_result") {
        const text = typeof payload.text === "string" ? payload.text : "";
        return { operationId, role, phase: "delta", asrText: text };
      }
    }

    if (role === "speech" && eventName === "tts_synthesized") {
      const wavPath = typeof payload.wav_path === "string" ? payload.wav_path : "";
      const turnId = typeof payload.turn_id === "string" ? payload.turn_id : undefined;
      const voiceLanguage = typeof payload.voice_language === "string" ? payload.voice_language : undefined;
      return { operationId, role, phase: "delta", ttsWavPath: wavPath, turnId, voiceLanguage };
    }

    if (role === "speech" && eventName === "tts_incremental_started") {
      const turnId = typeof payload.turn_id === "string" ? payload.turn_id : undefined;
      const displayText = typeof payload.display_text === "string" ? payload.display_text : "";
      return { operationId, role, phase: "delta", ttsIncrementalStarted: true, ttsIncrementalDisplayText: displayText, turnId };
    }

    if (role === "speech" && eventName === "tts_segment_synthesized") {
      const wavPath = typeof payload.wav_path === "string" ? payload.wav_path : "";
      const segmentId = typeof payload.segment_id === "number" ? payload.segment_id : 0;
      const sequence = typeof payload.sequence === "number" ? payload.sequence : 0;
      const durationMs = typeof payload.duration_ms === "number" ? payload.duration_ms : 0;
      const pauseAfterMs = typeof payload.pause_after_ms === "number" ? payload.pause_after_ms : 0;
      const turnId = typeof payload.turn_id === "string" ? payload.turn_id : undefined;
      const voiceLanguage = typeof payload.voice_language === "string" ? payload.voice_language : undefined;
      return { operationId, role, phase: "delta", ttsSegmentWavPath: wavPath, ttsSegmentId: segmentId, ttsSegmentSequence: sequence, ttsSegmentDurationMs: durationMs, ttsSegmentPauseAfterMs: pauseAfterMs, turnId, voiceLanguage };
    }

    if (role === "speech" && eventName === "tts_incremental_committed") {
      const turnId = typeof payload.turn_id === "string" ? payload.turn_id : undefined;
      const voiceLanguage = typeof payload.voice_language === "string" ? payload.voice_language : undefined;
      return { operationId, role, phase: "delta", ttsIncrementalCommitted: true, turnId, voiceLanguage };
    }

    if (role === "speech" && eventName === "tts_cancelled") {
      const turnId = typeof payload.turn_id === "string" ? payload.turn_id : undefined;
      const voiceLanguage = typeof payload.voice_language === "string" ? payload.voice_language : undefined;
      return { operationId, role, phase: "cancelled", statusText: "ready", turnId, voiceLanguage };
    }

    if (role === "media" && eventName === "vision_result") {
      const summary = typeof payload.summary === "string" ? payload.summary : "";
      const followUpKind =
        typeof payload.follow_up_kind === "string" ? payload.follow_up_kind : undefined;
      const capturePath =
        typeof payload.capture_path === "string" ? payload.capture_path : undefined;
      return {
        operationId,
        role,
        phase: "delta",
        visionSummary: summary,
        visionFollowUpKind: followUpKind,
        visionCapturePath: capturePath,
      };
    }

    if (role === "memory" && eventName === "consolidated") {
      const mood = typeof payload.mood === "string" ? payload.mood : null;
      const intimacy = typeof payload.intimacy === "number" ? payload.intimacy : null;
      return { operationId, role, phase: "delta", mood: mood ?? undefined, intimacy };
    }
  }

  if (!isObjectOperationTerminal(event)) {
    return { operationId, role, phase: "ignored" };
  }

  const phase = event.status as ObjectRuntimeEventPhase;
  if (role === "dialogue") {
    state.activeDialogueOperationIds.delete(operationId);
    if (phase === "failed" || phase === "cancelled") {
      return {
        operationId,
        role,
        phase,
        submissionLocked: false,
        statusText: phase === "cancelled" ? "ready" : "error",
        message: objectEventMessage(event),
      };
    }
    if (state.activeDialogueOperationIds.size === 0) {
      return {
        operationId,
        role,
        phase,
        submissionLocked: false,
        ...(state.activeSpeechOperationIds.size === 0 ? { statusText: "ready" } : {}),
      };
    }
    return { operationId, role, phase };
  }

  if (role === "media") {
    state.activeMediaOperationIds.delete(operationId);
    const followUpKind =
      typeof payload.follow_up_kind === "string" ? payload.follow_up_kind : undefined;
    const capturePath =
      typeof payload.capture_path === "string" ? payload.capture_path : undefined;
    return {
      operationId,
      role,
      phase,
      mediaBusy: state.activeMediaOperationIds.size > 0,
      resetThinkingStatus: state.activeMediaOperationIds.size === 0,
      message: phase === "failed" ? objectEventMessage(event) : "",
      visionFollowUpKind: followUpKind,
      visionCapturePath: capturePath,
    };
  }

  if (role === "speech") {
    state.activeSpeechOperationIds.delete(operationId);
    state.activeSpeechRoutes.delete(operationId);
    if (phase === "failed" || phase === "cancelled") {
      return {
        operationId,
        role,
        phase,
        statusText: "ready",
        message: objectEventMessage(event),
      };
    }
    return { operationId, role, phase };
  }

  if (role === "renderer") {
    const renderState = payload.render_state;
    if (renderState && typeof renderState === "object" && !Array.isArray(renderState)) {
      const objectId =
        typeof (renderState as Record<string, unknown>).object_id === "string"
          ? ((renderState as Record<string, unknown>).object_id as string)
          : event.source;
      state.renderObjects.set(objectId, renderState as Record<string, unknown>);
      return { operationId, role, phase, renderObjectId: objectId };
    }
  }

  if (role === "agent") {
    const capabilityId = typeof payload.capability_id === "string" ? payload.capability_id : "";
    state.activeCapabilityOps.delete(operationId);
    const labelInfo = getCapabilityLabel(capabilityId);
    return {
      operationId,
      role,
      phase,
      capabilityEvent: {
        phase: phase === "finished" ? "finished" : phase === "failed" ? "failed" : "cancelled",
        capabilityId,
        label: labelInfo?.label ?? capabilityId,
        emoji: labelInfo?.emoji ?? "⚙️",
      },
    };
  }

  return { operationId, role, phase };
};
