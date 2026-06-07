import { useCallback } from "react";
import {
  commandBus,
  type DialogueInterruptionKind,
  type DialogueInterruptionRequest,
  type DialogueTextOptions,
} from "./commandBus";
import type { AudioStopReason } from "./audio";
import { applyVisibleInterruptionOutcome } from "./interruptionOutcome";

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
}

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
}: UseCompanionChatControllerParams) => {
  const submitUserPrompt = useCallback(async (promptText: string, options: DialogueTextOptions = {}) => {
    if (!promptText.trim()) return;

    const nextOptions = { ...options };
    if (statusText === "speaking") {
      const outcome = await commandBus.interruptDialogue(audio.getInterruptionRequest("direct_send"));
      applyVisibleInterruptionOutcome(outcome, setIntimacy);
    }

    setSubmissionLocked(true);
    dialogueStream.beginStream("Normal");
    audio.stopAudio("replacement");
    setStatusText("thinking");

    try {
      bubbles.showUserBubble(promptText, 7000);
      await commandBus.sendDialogueText(promptText, nextOptions);
      scheduleDialogueIdleFinish(45000);
    } catch (err) {
      console.error("Chat error:", err);
      dialogueStream.markFinalized();
      dialogueStream.clearIdleTimer();
      showSystemNotice(`对话发生错误：${String(err)}`, 9000);
      setStatusText("ready");
      setSubmissionLocked(false);
    }
  }, [
    audio,
    bubbles,
    dialogueStream,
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
    await submitUserPrompt(userPrompt);
  }, [inputText, submissionLocked, setInputText, submitUserPrompt]);

  return {
    sendPrompt,
    submitUserPrompt,
  };
};
