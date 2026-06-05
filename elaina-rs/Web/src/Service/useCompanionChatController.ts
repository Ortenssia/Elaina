import { useCallback } from "react";
import { commandBus, type DialogueTextOptions } from "./commandBus";

interface CompanionChatAudio {
  stopAudio: () => void;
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
  inputDisabled: boolean;
  inputText: string;
  scheduleDialogueIdleFinish: (durationMs?: number) => void;
  setInputDisabled: (disabled: boolean) => void;
  setInputText: (text: string) => void;
  setStatusText: (statusText: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
}

export const useCompanionChatController = ({
  audio,
  bubbles,
  dialogueStream,
  inputDisabled,
  inputText,
  scheduleDialogueIdleFinish,
  setInputDisabled,
  setInputText,
  setStatusText,
  showSystemNotice,
}: UseCompanionChatControllerParams) => {
  const submitUserPrompt = useCallback(async (promptText: string, options: DialogueTextOptions = {}) => {
    if (!promptText.trim()) return;

    setInputDisabled(true);
    dialogueStream.beginStream("Normal");
    audio.stopAudio();
    setStatusText("thinking");

    try {
      bubbles.showUserBubble(promptText, 7000);
      await commandBus.sendDialogueText(promptText, options);
      scheduleDialogueIdleFinish(45000);
    } catch (err) {
      console.error("Chat error:", err);
      dialogueStream.markFinalized();
      dialogueStream.clearIdleTimer();
      showSystemNotice(`对话发生错误：${String(err)}`, 9000);
      setStatusText("ready");
      setInputDisabled(false);
    }
  }, [
    audio,
    bubbles,
    dialogueStream,
    scheduleDialogueIdleFinish,
    setInputDisabled,
    setStatusText,
    showSystemNotice,
  ]);

  const sendPrompt = useCallback(async () => {
    if (!inputText.trim() || inputDisabled) return;

    const userPrompt = inputText.trim();
    setInputText("");
    await submitUserPrompt(userPrompt);
  }, [inputText, inputDisabled, setInputText, submitUserPrompt]);

  return {
    sendPrompt,
    submitUserPrompt,
  };
};
