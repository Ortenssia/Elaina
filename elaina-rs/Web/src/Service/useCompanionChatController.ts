import { useCallback, useRef } from "react";
import {
  commandBus,
  type DialogueInterruptionKind,
  type DialogueInterruptionRequest,
  type DialogueTextDraftOptions,
  type DialogueTextOptions,
} from "./commandBus";
import type { AudioStopReason } from "./audio";
import { applyVisibleInterruptionOutcome } from "./interruptionOutcome";
import { invalidateDelayedProactiveDialogue } from "./proactiveVisionRouting";

interface CompanionChatAudio {
  getInterruptionRequest: (kind: DialogueInterruptionKind) => DialogueInterruptionRequest;
  stopAudio: (reason?: AudioStopReason) => void;
}

interface CompanionChatBubbles {
  showUserBubble: (text: string, durationMs?: number) => void;
}

interface CompanionChatDialogueStream {
  beginStream: (mood?: string) => void;
  clearIdleTimer: () => void;
  markFinalized: () => void;
}

interface UseCompanionChatControllerParams {
  audio: CompanionChatAudio;
  bubbles: CompanionChatBubbles;
  dialogueStream: CompanionChatDialogueStream;
  submissionLocked: boolean;
  inputText: string;
  scheduleDialogueIdleFinish: (durationMs?: number) => void;
  setSubmissionLocked: (disabled: boolean) => void;
  setInputText: (text: string) => void;
  setIntimacy: (intimacy: number) => void;
  setStatusText: (statusText: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
  statusText: string;
  dialogueSessionId: string;
}

export interface DialogueSubmissionPresentation {
  handoffLockToken?: string;
  initialMood?: string;
  showUserBubble?: boolean;
}

const isCanonicalSubmissionLockToken = (value: unknown): value is string => (
  typeof value === "string"
  && value === value.trim()
  && /^[A-Za-z0-9._:-]{1,128}$/.test(value)
);

export const useCompanionChatController = ({
  audio,
  bubbles,
  dialogueStream,
  submissionLocked,
  inputText,
  scheduleDialogueIdleFinish,
  setSubmissionLocked,
  setInputText,
  setIntimacy,
  setStatusText,
  showSystemNotice,
  statusText,
  dialogueSessionId,
}: UseCompanionChatControllerParams) => {
  const submissionLockedRef = useRef(submissionLocked);
  const submissionLockOwnerRef = useRef<string | null>(null);
  if (submissionLockOwnerRef.current === null) {
    submissionLockedRef.current = submissionLocked;
  }

  const reserveSubmissionLock = useCallback((token: string) => {
    if (!isCanonicalSubmissionLockToken(token) || submissionLockedRef.current) {
      return false;
    }
    submissionLockOwnerRef.current = token;
    submissionLockedRef.current = true;
    setSubmissionLocked(true);
    return true;
  }, [setSubmissionLocked]);

  const releaseSubmissionLock = useCallback((token: string) => {
    if (
      !isCanonicalSubmissionLockToken(token)
      || submissionLockOwnerRef.current !== token
    ) {
      return;
    }
    submissionLockOwnerRef.current = null;
    submissionLockedRef.current = false;
    setSubmissionLocked(false);
  }, [setSubmissionLocked]);

  const submitUserPrompt = useCallback(async (
    promptText: string,
    options: DialogueTextDraftOptions = {},
    presentation: DialogueSubmissionPresentation = {},
  ) => {
    if (!promptText.trim()) return false;
    const handoffToken = presentation.handoffLockToken;
    if (submissionLockedRef.current) {
      if (
        !isCanonicalSubmissionLockToken(handoffToken)
        || submissionLockOwnerRef.current !== handoffToken
      ) {
        return false;
      }
      submissionLockOwnerRef.current = null;
      submissionLockedRef.current = true;
      setSubmissionLocked(true);
    } else {
      if (handoffToken !== undefined) return false;
      submissionLockedRef.current = true;
      setSubmissionLocked(true);
    }
    if (options.turnContext?.origin !== "timed_roast") {
      invalidateDelayedProactiveDialogue();
    }

    const nextOptions: DialogueTextOptions = {
      ...options,
      sessionId: options.sessionId?.trim() || dialogueSessionId,
    };
    try {
      if (statusText === "speaking") {
        const outcome = await commandBus.interruptDialogue(audio.getInterruptionRequest("direct_send"));
        applyVisibleInterruptionOutcome(outcome, setIntimacy);
      }
      dialogueStream.beginStream(presentation.initialMood ?? "Normal");
      audio.stopAudio("replacement");
      setStatusText("thinking");
      if (presentation.showUserBubble !== false) bubbles.showUserBubble(promptText, 7000);
      await commandBus.sendDialogueText(promptText, nextOptions);
      scheduleDialogueIdleFinish(45000);
      return true;
    } catch (err) {
      console.error("Chat error:", err);
      dialogueStream.markFinalized();
      dialogueStream.clearIdleTimer();
      showSystemNotice(`对话发生错误：${String(err)}`, 9000);
      setStatusText("ready");
      submissionLockOwnerRef.current = null;
      submissionLockedRef.current = false;
      setSubmissionLocked(false);
      return false;
    }
  }, [
    audio,
    bubbles,
    dialogueStream,
    dialogueSessionId,
    scheduleDialogueIdleFinish,
    setSubmissionLocked,
    setIntimacy,
    setStatusText,
    showSystemNotice,
    statusText,
  ]);

  const sendPrompt = useCallback(async () => {
    if (!inputText.trim() || submissionLocked) return;

    const userPrompt = inputText.trim();
    setInputText("");
    await submitUserPrompt(userPrompt, {
      sessionId: dialogueSessionId,
      turnContext: {
        origin: "direct",
      },
    });
  }, [dialogueSessionId, inputText, submissionLocked, setInputText, submitUserPrompt]);

  return {
    releaseSubmissionLock,
    reserveSubmissionLock,
    sendPrompt,
    submitUserPrompt,
  };
};
