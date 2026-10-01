import { useEffect, useRef } from "react";
import { getRandomDialogue, getRandomHoverGreeting, getRandomLongHoverGreeting } from "../dialogues";
import { commandBus } from "./commandBus";
import type { RuntimeConfig } from "./tts";
import { isModelRouteEnabled } from "./settings/modelRoutePolicy";
import { shouldArmLongHoverGreeting } from "./hoverGreetingPolicy";
import type { CompanionAudioPlaybackCallbacks } from "./useCompanionAudio";
import type { Opening } from "./openingGenerator";
import { lookupOpeningAudio, openingVoiceText } from "./openingAudio";
import {
  armProactiveVisionFollowUp,
  captureProactiveDialogueGeneration,
  isProactiveDialogueGenerationCurrent,
  TIMED_ROAST_TURN_CONTEXT,
} from "./proactiveVisionRouting";
import { readAudioSurfaceOwner } from "./audioSurfaceLease";
import type { DialogueTextDraftOptions } from "./commandBus";
import type { DialogueSubmissionPresentation } from "./useCompanionChatController";

interface CompanionInteractionAudio {
  beginPlaybackIntent: () => number;
  isPlaybackIntentCurrent: (intentEpoch: number) => boolean;
  playWav: (wavPath: string, callbacks?: CompanionAudioPlaybackCallbacks) => void;
}

interface CompanionInteractionBubbles {
  clearBubbleTimer: () => void;
  showBubble: (text: string, durationMs?: number) => void;
}

interface CompanionInteractionStream {
  replaceText: (zh: string, ja: string, en?: string) => void;
  currentText: () => string;
}

interface UseCompanionInteractionsParams {
  audio: CompanionInteractionAudio;
  bubbles: CompanionInteractionBubbles;
  dialogueStream: CompanionInteractionStream;
  submissionLocked: boolean;
  intimacy: number;
  runtimeConfig: RuntimeConfig | null;
  showPlatform: boolean;
  statusText: string;
  voiceEnabled: boolean;
  windowHovered: boolean;
  scheduleBubbleHide: (durationMs?: number) => void;
  setCurrentMood: (mood: string) => void;
  setIntimacy: (intimacy: number) => void;
  setMascotMood: (mood: string) => void;
  setMotionGroup: (motionGroup: string) => void;
  setStatusText: (statusText: string) => void;
  speakText: (text: string, moodName: string) => Promise<boolean>;
  /** True while the Settings panel is open (suppresses proactive roast). */
  settingsOpen: boolean;
  /** True while another media/submission operation is active. */
  mediaBusy: boolean;
  /** Active scoped visual-roast grant state. `null`/`granted=false` means
   * the timed roast stays text-only (no desktop capture). */
  visualRoastGrant: { granted: boolean } | null;
  /** Visible-notice helper used before automatic capture and on failure. */
  showNotice: (text: string, durationMs?: number) => void;
  /** Fully suppress the companion UI while an automatic desktop capture runs. */
  setCaptureSuppressed: (suppressed: boolean) => void;
  submitUserPrompt: (
    text: string,
    options?: DialogueTextDraftOptions,
    presentation?: DialogueSubmissionPresentation,
  ) => Promise<boolean>;
}

export const useCompanionInteractions = ({
  audio,
  bubbles,
  dialogueStream,
  submissionLocked,
  intimacy,
  runtimeConfig,
  showPlatform,
  statusText,
  voiceEnabled,
  windowHovered,
  scheduleBubbleHide,
  setCurrentMood,
  setIntimacy,
  setMascotMood,
  setMotionGroup,
  setStatusText,
  speakText,
  settingsOpen,
  mediaBusy,
  visualRoastGrant,
  showNotice,
  setCaptureSuppressed,
  submitUserPrompt,
}: UseCompanionInteractionsParams) => {
  const longHoverGreetingShownRef = useRef(false);

  const playVoiceFile = (wavPath: string, intentEpoch: number) => {
    if (
      !voiceEnabled
      || readAudioSurfaceOwner() !== "companion"
      || !audio.isPlaybackIntentCurrent(intentEpoch)
    ) return;
    setStatusText("speaking");
    bubbles.clearBubbleTimer();
    const finishPlayback = () => {
      if (!audio.isPlaybackIntentCurrent(intentEpoch)) return;
      setStatusText("ready");
      scheduleBubbleHide(1500);
    };
    audio.playWav(wavPath, {
      intentEpoch,
      onCompleted: finishPlayback,
      onFailed: finishPlayback,
      onStopped: finishPlayback,
    });
  };

  const playInteractiveVoice = async (
    partName: string,
    dialogueKey: string | undefined,
    intentEpoch: number,
  ) => {
    try {
      const voice = await commandBus.resolveInteractiveVoice(partName, dialogueKey, intimacy);
      playVoiceFile(voice.wav_path, intentEpoch);
    } catch (err) {
      console.warn("No pre-recorded interaction voice found:", err);
      if (
        readAudioSurfaceOwner() === "companion"
        && audio.isPlaybackIntentCurrent(intentEpoch)
      ) setStatusText("ready");
    }
  };

  const handlePartClick = async (partName: string) => {
    const intentEpoch = audio.beginPlaybackIntent();

    if (partName === "head" || partName === "body") {
      const dialogue = getRandomDialogue(partName, intimacy);

      setMotionGroup(dialogue.motion);
      setMascotMood(dialogue.mood);
      setCurrentMood(dialogue.mood);

      dialogueStream.replaceText(dialogue.zh, dialogue.ja);
      scheduleBubbleHide(8000);

      void playInteractiveVoice(partName, dialogue.key, intentEpoch);

      try {
        const interaction = partName === "head" ? "head" : "body";
        const next = await commandBus.recordCompanionInteraction(interaction);
        setIntimacy(next);
      } catch (err) {
        // Background intimacy sync is best-effort; the visible interaction already happened.
      }
    }
  };

  const triggerHoverGreeting = () => {
    const intentEpoch = audio.beginPlaybackIntent();
    const greeting = getRandomHoverGreeting();
    setMascotMood(greeting.mood);
    setCurrentMood(greeting.mood);
    setMotionGroup(greeting.motion);
    dialogueStream.replaceText(greeting.zh, greeting.ja);
    scheduleBubbleHide(6000);
    void playInteractiveVoice("idle", undefined, intentEpoch);
  };

  const showWelcomeBubble = (chosen: Opening) => {
    const voiceLang = runtimeConfig?.companion.tts_speech_language ?? 'ja';
    const voiceText = openingVoiceText(chosen, voiceLang);

    dialogueStream.replaceText(chosen.zh, chosen.ja, chosen.en);
    if (voiceEnabled) {
      const intentEpoch = audio.beginPlaybackIntent();
      bubbles.clearBubbleTimer();
      void (async () => {
        let wavPath: string | undefined;
        try { wavPath = (await lookupOpeningAudio([chosen], voiceLang))[0]?.wav_path; }
        catch (error) { console.warn("Opening audio cache lookup failed:", error); }
        if (!audio.isPlaybackIntentCurrent(intentEpoch) || readAudioSurfaceOwner() !== "companion") return;
        if (wavPath) {
          playVoiceFile(wavPath, intentEpoch);
        } else {
          const accepted = await speakText(voiceText, chosen.mood);
          if (!accepted && dialogueStream.currentText() === chosen.zh) scheduleBubbleHide(12000);
        }
      })();
    } else {
      scheduleBubbleHide(12000);
    }
  };

  // ── Timed proactive roast ──────────────────────────────────────────
  // When the scoped visual-roast grant is active, a timed roast captures
  // the desktop, requests a bounded visual summary, and grounds the roast
  // in it. When the grant is off (or any gate fails) the roast stays
  // text-only. Visual capture never occurs in Focus/Quiet mode, while
  // another submission/media operation is active, while Settings is open,
  // or more often than the configured interval.
  useEffect(() => {
    const intervalMinutes = runtimeConfig?.companion.roast.intervalMinutes ?? 0;
    if (!runtimeConfig?.companion.proactive_companion || intervalMinutes <= 0 || showPlatform)
      return;

    const textOnlyRoast = (generation: number) => {
      if (!isProactiveDialogueGenerationCurrent(generation)) return;
      void submitUserPrompt(
        `请进行一次定时围观吐槽，风格=${runtimeConfig.companion.roast.style}，长度=${runtimeConfig.companion.roast.length}。不要等待用户提问，直接评价当前状态或桌面陪伴氛围。`,
        {
          sessionId: runtimeConfig.companion.session_id,
          turnContext: TIMED_ROAST_TURN_CONTEXT,
        },
        { initialMood: "Teasing", showUserBubble: false },
      );
    };

    const runVisualRoast = async (generation: number) => {
      // Visible notice before every automatic capture (privacy).
      showNotice("定时围观吐槽：我要看一眼桌面啦，看完马上删除截图。", 3500);
      let capturePath: string | null = null;
      try {
        await new Promise((resolve) => window.setTimeout(resolve, 450));
        setCaptureSuppressed(true);
        await new Promise((resolve) => window.setTimeout(resolve, 180));
        const captureResult = await commandBus.dispatchProactiveVisualRoastCapture();
        capturePath = (captureResult.payload.path as string | undefined) ?? null;
        setCaptureSuppressed(false);
        if (!captureResult.ok || !capturePath) {
          // Capture failed (grant revoked, platform unsupported, etc.).
          // Fall back truthfully to a non-visual roast — do not claim to
          // have seen the desktop.
          showNotice("桌面截取未成功，改为普通围观吐槽。", 3000);
          textOnlyRoast(generation);
          return;
        }

        if (
          !isProactiveDialogueGenerationCurrent(generation)
          || !armProactiveVisionFollowUp(generation)
        ) {
          await commandBus.cleanupCapture(capturePath);
          return;
        }
        // Bounded visual summary for the roast only. The raw path never
        // reaches the model-facing prompt — only this summary does.
        await commandBus.analyzeVision({
          instruction:
            "用简短、隐私安全的方式描述当前桌面的整体氛围与主要活动（不要输出任何密码、口令、令牌、邮箱、手机号或文件名等敏感细节），用于陪伴吐槽。",
          image_paths: [capturePath],
          follow_up_kind: "proactive_roast",
          capture_path: capturePath,
        });
      } catch (err) {
        setCaptureSuppressed(false);
        console.error("Proactive visual roast failed:", err);
        showNotice("围观吐槽的视觉分析失败，改为普通吐槽。", 3000);
        if (capturePath) {
          try {
            await commandBus.cleanupCapture(capturePath);
          } catch (cleanupError) {
            console.error("Proactive capture cleanup failed:", cleanupError);
          }
        }
        textOnlyRoast(generation);
      }
    };

    const runTimedRoast = async () => {
      // Readiness + proactive-mode gates.
      if (submissionLocked || statusText !== "ready") return;
      if (showPlatform || mediaBusy || settingsOpen) return;
      const generation = captureProactiveDialogueGeneration();
      try {
        const proactiveOs = await commandBus.getProactiveOs();
        if (proactiveOs.current_mode !== "companion") return;
      } catch (err) {
        console.warn("Timed roast skipped because proactive mode could not be read:", err);
        return;
      }
      if (!isProactiveDialogueGenerationCurrent(generation)) return;

      const visualEnabled = visualRoastGrant?.granted === true
        && isModelRouteEnabled(runtimeConfig.vision_primary);
      if (visualEnabled) {
        await runVisualRoast(generation);
      } else {
        textOnlyRoast(generation);
      }
    };

    const timer = window.setInterval(() => {
      void runTimedRoast();
    }, intervalMinutes * 60_000);
    return () => window.clearInterval(timer);
  }, [
    runtimeConfig,
    submissionLocked,
    statusText,
    showPlatform,
    mediaBusy,
    settingsOpen,
    visualRoastGrant,
    showNotice,
    setCaptureSuppressed,
    submitUserPrompt,
  ]);

  useEffect(() => {
    if (!windowHovered || showPlatform) {
      longHoverGreetingShownRef.current = false;
      return;
    }
    if (
      !shouldArmLongHoverGreeting(
        windowHovered,
        showPlatform,
        longHoverGreetingShownRef.current,
      )
    ) {
      return;
    }

    const timer = window.setTimeout(() => {
      if (statusText === "ready" && !submissionLocked) {
        longHoverGreetingShownRef.current = true;
        const greeting = getRandomLongHoverGreeting();
        if (greeting) {
          setMascotMood(greeting.mood);
          setCurrentMood(greeting.mood);
          setMotionGroup(greeting.motion);
          dialogueStream.replaceText(greeting.zh, greeting.ja);
          scheduleBubbleHide(8000);
          const intentEpoch = audio.beginPlaybackIntent();
          void playInteractiveVoice("idle", undefined, intentEpoch);
        }
      }
    }, 3500);

    return () => window.clearTimeout(timer);
  }, [windowHovered, statusText, submissionLocked, showPlatform]);

  return {
    handlePartClick,
    showWelcomeBubble,
    triggerHoverGreeting,
  };
};
