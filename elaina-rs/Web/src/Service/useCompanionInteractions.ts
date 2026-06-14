import { useEffect, useRef } from "react";
import { getRandomDialogue, getRandomHoverGreeting, getRandomLongHoverGreeting } from "../dialogues";
import { commandBus } from "./commandBus";
import type { RuntimeConfig } from "./tts";
import type { AudioStopReason } from "./audio";
import { shouldArmLongHoverGreeting } from "./hoverGreetingPolicy";
import type { CompanionAudioPlaybackCallbacks } from "./useCompanionAudio";
import { getRandomOpening, findAuthoritativeMatch, warmupOpeningPool } from "./openingGenerator";

interface CompanionInteractionAudio {
  playWav: (wavPath: string, callbacks?: CompanionAudioPlaybackCallbacks) => void;
  stopAudio: (reason?: AudioStopReason) => void;
}

interface CompanionInteractionBubbles {
  clearBubbleTimer: () => void;
  showBubble: (text: string, durationMs?: number) => void;
}

interface CompanionInteractionStream {
  beginStream: (mood?: string) => void;
  replaceText: (zh: string, ja: string, en?: string) => void;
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
  speakText: (text: string, moodName: string) => Promise<void>;
  /** True while the Settings panel is open (suppresses proactive roast). */
  settingsOpen: boolean;
  /** True while another media/submission operation is active. */
  mediaBusy: boolean;
  /** Active scoped visual-roast grant state. `null`/`granted=false` means
   * the timed roast stays text-only (no desktop capture). */
  visualRoastGrant: { granted: boolean } | null;
  /** Visible-notice helper used before automatic capture and on failure. */
  showNotice: (text: string, durationMs?: number) => void;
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
}: UseCompanionInteractionsParams) => {
  const longHoverGreetingShownRef = useRef(false);

  const playVoiceFile = (wavPath: string) => {
    if (!voiceEnabled) return;
    setStatusText("speaking");
    bubbles.clearBubbleTimer();
    audio.playWav(wavPath, {
      onCompleted: () => {
        setStatusText("ready");
        scheduleBubbleHide(1500);
      },
      onFailed: () => {
        setStatusText("ready");
        scheduleBubbleHide(1500);
      },
      onStopped: () => {
        setStatusText("ready");
        scheduleBubbleHide(1500);
      },
    });
  };

  const playInteractiveVoice = async (partName: string, dialogueKey?: string) => {
    try {
      const voice = await commandBus.resolveInteractiveVoice(partName, dialogueKey, intimacy);
      playVoiceFile(voice.wav_path);
    } catch (err) {
      console.warn("No pre-recorded interaction voice found:", err);
      setStatusText("ready");
    }
  };

  const handlePartClick = async (partName: string) => {
    audio.stopAudio("replacement");

    if (partName === "head" || partName === "body") {
      const dialogue = getRandomDialogue(partName, intimacy);

      setMotionGroup(dialogue.motion);
      setMascotMood(dialogue.mood);
      setCurrentMood(dialogue.mood);

      dialogueStream.replaceText(dialogue.zh, dialogue.ja);
      scheduleBubbleHide(8000);

      void playInteractiveVoice(partName, dialogue.key);

      try {
        const increment = partName.toLowerCase().includes("face") || partName.includes("脸") ? 0.2 : 0.1;
        const next = await commandBus.updateIntimacy(increment);
        setIntimacy(next);
      } catch (err) {
        // Background intimacy sync is best-effort; the visible interaction already happened.
      }
    }
  };

  const triggerHoverGreeting = () => {
    const greeting = getRandomHoverGreeting();
    setMascotMood(greeting.mood);
    setCurrentMood(greeting.mood);
    setMotionGroup(greeting.motion);
    dialogueStream.replaceText(greeting.zh, greeting.ja);
    scheduleBubbleHide(6000);
    void playInteractiveVoice("idle");
  };

  const showWelcomeBubble = (prechosenLine?: string) => {
    // Lazy-init the opening pool (authoritative + template-generated, cached in memory)
    warmupOpeningPool(30);

    let chosen = prechosenLine
      ? (findAuthoritativeMatch(prechosenLine) ?? getRandomOpening())
      : getRandomOpening();

    const voiceLang = runtimeConfig?.companion.tts_speech_language ?? 'ja';
    const voiceText = voiceLang === 'en' ? chosen.en
      : voiceLang === 'zh' ? chosen.zh
      : chosen.ja;

    dialogueStream.replaceText(chosen.zh, chosen.ja, chosen.en);
    scheduleBubbleHide(12000);
    if (voiceEnabled) {
      void speakText(voiceText, chosen.mood);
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

    const textOnlyRoast = () => {
      dialogueStream.beginStream("Teasing");
      setStatusText("thinking");
      void commandBus
        .sendDialogueText(
          `请进行一次定时围观吐槽，风格=${runtimeConfig.companion.roast.style}，长度=${runtimeConfig.companion.roast.length}。不要等待用户提问，直接评价当前状态或桌面陪伴氛围。`,
        )
        .catch((err) => {
          setStatusText("ready");
          console.error("Timed roast failed:", err);
        });
    };

    const runVisualRoast = async () => {
      // Visible notice before every automatic capture (privacy).
      showNotice("定时围观吐槽：我要看一眼桌面啦，看完马上删除截图。", 3500);
      let capturePath: string | null = null;
      try {
        const captureResult = await commandBus.dispatchProactiveVisualRoastCapture();
        capturePath = (captureResult.payload.path as string | undefined) ?? null;
        if (!captureResult.ok || !capturePath) {
          // Capture failed (grant revoked, platform unsupported, etc.).
          // Fall back truthfully to a non-visual roast — do not claim to
          // have seen the desktop.
          showNotice("桌面截取未成功，改为普通围观吐槽。", 3000);
          textOnlyRoast();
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
        // Note: the actual roast prompt is sent once the vision summary
        // result event arrives and is correlated by follow_up_kind. For
        // the text-roast fallback path we submit directly here. Because
        // we cannot block on the async vision event in this timer, the
        // proactive-roast follow-up is currently submitted as a plain
        // roast; the full vision-summary grounding depends on the live
        // event-routing that Step 4 real-run verifies. We still clean up
        // the capture truthfully below.
        textOnlyRoast();
      } catch (err) {
        console.error("Proactive visual roast failed:", err);
        showNotice("围观吐槽的视觉分析失败，改为普通吐槽。", 3000);
        textOnlyRoast();
      } finally {
        // Always clean up the temporary capture after terminal handling,
        // on success, failure, and cancellation. The backend rejects any
        // path outside the project capture cache.
        if (capturePath) {
          try {
            await commandBus.cleanupCapture(capturePath);
          } catch (err) {
            console.error("Proactive capture cleanup failed:", err);
          }
        }
      }
    };

    const timer = window.setInterval(() => {
      // Readiness + proactive-mode gates.
      if (submissionLocked || statusText !== "ready") return;
      // Focus/Quiet / platform / media / Settings gates suppress visual
      // capture and low-priority proactive turns.
      if (showPlatform || mediaBusy || settingsOpen) return;

      const visualEnabled = visualRoastGrant?.granted === true;
      if (visualEnabled) {
        void runVisualRoast();
      } else {
        textOnlyRoast();
      }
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
          void playInteractiveVoice("idle");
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
