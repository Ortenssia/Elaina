import { useEffect, useRef } from "react";
import {
  getRandomLongHoverGreeting,
  getTouchReaction,
  parseInteractionPart,
  TOUCH_ZONE_LABELS_ZH,
  type CompanionTouchGesture,
  type CompanionTouchZone,
} from "../dialogues";
import { commandBus } from "./commandBus";
import type { RuntimeConfig } from "./tts";
import { isModelRouteEnabled } from "./settings/modelRoutePolicy";
import { shouldArmLongHoverGreeting } from "./hoverGreetingPolicy";
import type { CompanionAudioPlaybackCallbacks } from "./useCompanionAudio";
import type { Opening } from "./openingGenerator";
import { openingVoiceText } from "./openingAudio";
import {
  armProactiveVisionFollowUp,
  captureProactiveDialogueGeneration,
  isProactiveDialogueGenerationCurrent,
  TIMED_ROAST_TURN_CONTEXT,
} from "./proactiveVisionRouting";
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
  statusText,
  voiceEnabled,
  windowHovered,
  scheduleBubbleHide,
  setCurrentMood,
  setIntimacy,
  setMascotMood,
  setMotionGroup,
  speakText,
  settingsOpen,
  mediaBusy,
  visualRoastGrant,
  showNotice,
  setCaptureSuppressed,
  submitUserPrompt,
}: UseCompanionInteractionsParams) => {
  const longHoverGreetingShownRef = useRef(false);
  const motionSeqRef = useRef(0);
  const comboStateRef = useRef<{ zone: CompanionTouchZone | null; count: number; lastAt: number }>({
    zone: null,
    count: 0,
    lastAt: 0,
  });
  const touchLlmTimerRef = useRef<number | null>(null);
  const touchLlmCooldownUntilRef = useRef(0);
  const submissionLockedRef = useRef(submissionLocked);
  submissionLockedRef.current = submissionLocked;
  const settingsOpenRef = useRef(settingsOpen);
  settingsOpenRef.current = settingsOpen;
  const pendingTouchRef = useRef<{
    zone: CompanionTouchZone;
    gesture: CompanionTouchGesture;
    combo: number;
    fallbackMood: string;
  } | null>(null);
  useEffect(() => {
    return () => {
      if (touchLlmTimerRef.current !== null) {
        window.clearTimeout(touchLlmTimerRef.current);
      }
    };
  }, []);

  const handlePartClick = async (rawPartName: string) => {
    const { zone, gesture } = parseInteractionPart(rawPartName);
    const now = Date.now();
    const prevCombo = comboStateRef.current;
    const combo =
      prevCombo.zone === zone && now - prevCombo.lastAt <= 6000
        ? prevCombo.count + 1
        : 1;
    comboStateRef.current = { zone, count: combo, lastAt: now };

    const dialogue = getTouchReaction(zone, gesture, intimacy, combo);

    // 0ms instant tactile reaction (monotonic nonce ensures repeated touches always re-trigger springs)
    motionSeqRef.current += 1;
    setMotionGroup(`${dialogue.motion}#${motionSeqRef.current}`);
    setMascotMood(dialogue.mood);
    setCurrentMood(dialogue.mood);

    const reasonRoute = runtimeConfig?.reason_primary;
    const reasonProviderCfg = reasonRoute?.provider ? runtimeConfig?.providers?.[reasonRoute.provider] : undefined;
    const isPlaceholder = (v?: string) => !v || !v.trim() || v.includes("${");
    const keyOptional =
      reasonProviderCfg?.api_type === "ollama"
      || reasonRoute?.provider === "LM Studio";
    const hasConfiguredLlm =
      isModelRouteEnabled(reasonRoute)
      && Boolean(reasonProviderCfg)
      && !isPlaceholder(reasonProviderCfg?.base_url)
      && (keyOptional || !isPlaceholder(reasonProviderCfg?.api_key));
    const canTriggerLlmNow =
      hasConfiguredLlm
      && !submissionLocked
      && !settingsOpen
      && now >= touchLlmCooldownUntilRef.current;

    if (canTriggerLlmNow) {
      // Coalesce rapid clicks (420ms) into a single tool-free fast-lane dynamic LLM reply.
      pendingTouchRef.current = {
        zone,
        gesture,
        combo,
        fallbackMood: dialogue.mood,
      };
      if (touchLlmTimerRef.current !== null) {
        window.clearTimeout(touchLlmTimerRef.current);
      }
      touchLlmTimerRef.current = window.setTimeout(() => {
        touchLlmTimerRef.current = null;
        const pending = pendingTouchRef.current;
        pendingTouchRef.current = null;
        if (!pending || submissionLockedRef.current || settingsOpenRef.current) return;
        touchLlmCooldownUntilRef.current = Date.now() + 1800;
        const partLabel = TOUCH_ZONE_LABELS_ZH[pending.zone];
        const gestureLabel =
          pending.gesture === "rub"
            ? "温柔地来回轻抚"
            : pending.combo >= 3
              ? `连续戳了 ${pending.combo} 下`
              : pending.combo === 2
                ? "又戳了一下"
                : "轻轻碰了一下";
        void submitUserPrompt(
          `[桌面触碰互动] 用户刚才${gestureLabel}你的${partLabel}（短时间内第 ${pending.combo} 次互动，当前亲密度 ${Math.round(intimacy)}/100）。请以伊蕾娜本人自然、鲜活、略带傲娇/调侃/害羞或反差感的口吻直接回应（1~2 句短口语即可，切忌客服腔或说教，也不要输出动作旁白）。`,
          {
            sessionId: runtimeConfig?.companion.session_id,
            turnContext: {
              origin: "direct",
              tool_policy: {
                allowed_capabilities: [],
                max_tool_calls: 0,
              },
            },
          },
          { initialMood: pending.fallbackMood, showUserBubble: false },
        );
      }, 420);
    } else if (!hasConfiguredLlm) {
      // Offline / unconfigured-model fallback ONLY: never overwrite an active dynamic LLM bubble
      // during cooldown or while a reply is streaming.
      dialogueStream.replaceText(dialogue.zh, dialogue.ja);
      scheduleBubbleHide(8000);
      if (voiceEnabled) {
        audio.beginPlaybackIntent();
        const voiceLang = runtimeConfig?.companion.tts_speech_language ?? "ja";
        const voiceText = voiceLang === "zh" ? dialogue.zh : dialogue.ja;
        void speakText(voiceText, dialogue.mood);
      }
    }
    try {
      const interaction =
        zone === "head" || zone === "cheek" || zone === "hand" ? "head" : "body";
      const next = await commandBus.recordCompanionInteraction(interaction);
      setIntimacy(next);
    } catch {
      // Background intimacy sync is best-effort; the visible interaction already happened.
    }
  };

  const showWelcomeBubble = (chosen: Opening) => {
    const voiceLang = runtimeConfig?.companion.tts_speech_language ?? 'ja';
    const voiceText = openingVoiceText(chosen, voiceLang);

    dialogueStream.replaceText(chosen.zh, chosen.ja, chosen.en);
    if (voiceEnabled) {
      audio.beginPlaybackIntent();
      bubbles.clearBubbleTimer();
      void (async () => {
        const accepted = await speakText(voiceText, chosen.mood);
        if (!accepted && dialogueStream.currentText() === chosen.zh) scheduleBubbleHide(12000);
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
    if (!runtimeConfig?.companion.proactive_companion || intervalMinutes <= 0)
      return;

    const textOnlyRoast = (generation: number) => {
      if (settingsOpenRef.current || !isProactiveDialogueGenerationCurrent(generation)) return;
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
          settingsOpenRef.current
          || !isProactiveDialogueGenerationCurrent(generation)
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
      if (mediaBusy || settingsOpen || settingsOpenRef.current) return;
      const generation = captureProactiveDialogueGeneration();
      try {
        const proactive = await commandBus.getProactiveMode();
        if (proactive.mode !== "companion") return;
      } catch (err) {
        console.warn("Timed roast skipped because proactive mode could not be read:", err);
        return;
      }
      if (settingsOpenRef.current || !isProactiveDialogueGenerationCurrent(generation)) return;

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
    mediaBusy,
    settingsOpen,
    visualRoastGrant,
    showNotice,
    setCaptureSuppressed,
    submitUserPrompt,
  ]);

  useEffect(() => {
    if (!windowHovered || settingsOpen) {
      longHoverGreetingShownRef.current = false;
      return;
    }
    if (
      !shouldArmLongHoverGreeting(
        windowHovered,
        longHoverGreetingShownRef.current,
      )
    ) {
      return;
    }

    const timer = window.setTimeout(() => {
      if (statusText === "ready" && !submissionLocked && !settingsOpenRef.current) {
        longHoverGreetingShownRef.current = true;
        const greeting = getRandomLongHoverGreeting();
        if (greeting) {
          setMascotMood(greeting.mood);
          setCurrentMood(greeting.mood);
          setMotionGroup(greeting.motion);
          dialogueStream.replaceText(greeting.zh, greeting.ja);
          scheduleBubbleHide(8000);
          audio.beginPlaybackIntent();
          if (voiceEnabled) {
            const voiceLang = runtimeConfig?.companion.tts_speech_language ?? "ja";
            const voiceText = voiceLang === "zh" ? greeting.zh : greeting.ja;
            void speakText(voiceText, greeting.mood);
          }
        }
      }
    }, 3500);

    return () => window.clearTimeout(timer);
  }, [windowHovered, statusText, submissionLocked, settingsOpen]);

  return {
    handlePartClick,
    showWelcomeBubble,
  };
};
