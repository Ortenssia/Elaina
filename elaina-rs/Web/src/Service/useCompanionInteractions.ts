import { useEffect, useRef } from "react";
import { getRandomDialogue, getRandomHoverGreeting, getRandomLongHoverGreeting } from "../dialogues";
import { commandBus } from "./commandBus";
import type { RuntimeConfig } from "./tts";
import type { AudioStopReason } from "./audio";
import { shouldArmLongHoverGreeting } from "./hoverGreetingPolicy";
import type { CompanionAudioPlaybackCallbacks } from "./useCompanionAudio";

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

    const dialogue = getRandomDialogue(partName, intimacy);

    setMotionGroup(dialogue.motion);
    setMascotMood(dialogue.mood);
    setCurrentMood(dialogue.mood);

    bubbles.showBubble(dialogue.zh, 8000);

    void playInteractiveVoice(partName, dialogue.key);

    try {
      const increment = partName.toLowerCase().includes("face") || partName.includes("脸") ? 0.2 : 0.1;
      const next = await commandBus.updateIntimacy(increment);
      setIntimacy(next);
    } catch (err) {
      // Background intimacy sync is best-effort; the visible interaction already happened.
    }
  };

  const triggerHoverGreeting = () => {
    const greeting = getRandomHoverGreeting();
    setMascotMood(greeting.mood);
    setCurrentMood(greeting.mood);
    setMotionGroup(greeting.motion);
    bubbles.showBubble(greeting.zh, 6000);
    void playInteractiveVoice("idle");
  };

  const showWelcomeBubble = (prechosenLine?: string) => {
    const hairs = ["灰色长发", "微风拂过的灰色秀发", "宛如丝绸般的灰发"];
    const hairsJa = ["灰色の長い髪", "風になびく美しい灰色の髪", "シルクのような灰色の髪"];
    const actions = [
      { zh: "乘着扫帚飞翔在晴空之中", ja: "箒に乗って青空を飛んでいる" },
      { zh: "漫步在充满异国情调的古老街道上", ja: "異国情緒あふれる古い街並みを歩いている" },
      { zh: "坐在安静的书屋角落静静看书", ja: "静かな書斎の片隅で本を読んでいる" },
    ];
    const qualities = [
      { zh: "美貌绝伦、连盛开的百花见了都自惭形秽", ja: "息をのむほど美しく、咲き誇る百花さえも羨む" },
      { zh: "才华横溢且气质高雅", ja: "性能に溢れ、非常にエレガント" },
      { zh: "聪明伶俐且举世无双", ja: "聡明で、この世に二つとない" },
    ];

    const hairIdx = Math.floor(Math.random() * hairs.length);
    const actionIdx = Math.floor(Math.random() * actions.length);
    const qualityIdx = Math.floor(Math.random() * qualities.length);

    const dynamicOpening = {
      zh: `在某个地方有一位旅人。她有着${hairs[hairIdx]}，此时正${actions[actionIdx].zh}。这位${qualities[qualityIdx].zh}的魔女，究竟是谁呢？——没错，就是本小姐（私です）。✨`,
      ja: `あるところに一人の旅人がいました。${hairsJa[hairIdx]}で、ちょうど${actions[actionIdx].ja}ところです。この${qualities[qualityIdx].ja}魔女は，いったい誰でしょうか？——そう、私意です。`,
    };

    const staticOpenings = [
      {
        zh: "在那个和平国洛贝塔里，有一位14岁就通过了魔术考试、成为史上最年轻见习魔女的少女。这位才华横溢、前途无量的美少女，究竟会是谁呢？——没错，就是本小姐！✨",
        ja: "平和国ロベッタに、14歳で魔術試験に合格した、史上最年少の見習い魔女がいます。そう、いったい誰でしょうか？——そう、私です！",
      },
      {
        zh: "戴着这枚彰显魔女（魔女）身份的胸针，披着一头灰色秀发（灰色の髪），其美貌与才能散发的光芒，连太阳见了都不由眯起眼睛的美女，究竟是谁呢？——没错，就是本小姐（私です）——『灰の魔女（灰之魔女）』。",
        ja: "この魔女の証であるブローチを付け、灰色の長い髪をなびかせ、その美貌と才能の輝きに太陽も目を細める美女は、いったい誰でしょうか？——そう、私です。",
      },
      {
        zh: "这位不输给色彩斑斓的鲜花，美得如花般绽放的人是谁呢？——没错，就是本小姐（私です）——『灰の魔女（灰之魔女）』。",
        ja: "色とりどりの花に負けないほど、花のように美しく咲いているこの人は誰でしょうか？——そう、私です。",
      },
      {
        zh: "有人说，旅途中最美的风景，不是山川大地，而是走在路上那个灰发少女（灰色の髪の少女）的背影——当然，那个人就是本小姐（私です）。",
        ja: "旅の途中で最も美しい景色は、山や川ではなく、道を歩くあの灰色の髪の少女の後ろ姿だと言う人がいます——当然、その人は私です。",
      },
      {
        zh: "无论走到哪里，都会让周围的空气变得明亮起来；无论遇到什么，都能以优雅从容的姿态化解——这样完美的少女，就是本小姐（私です）——「灰の魔女（灰之魔女）」。",
        ja: "どこへ行っても周囲の空気を明るくし、何があっても優雅で落ち着いた態度で解決する——そんな完璧な少女は、私です。「灰の魔女」。",
      },
    ];

    let chosen = dynamicOpening;
    if (prechosenLine) {
      const matched = staticOpenings.find(
        (opening) =>
          prechosenLine.startsWith(opening.zh.slice(0, 10)) ||
          opening.zh.startsWith(prechosenLine.slice(0, 10)),
      );
      if (matched) {
        chosen = matched;
      }
    } else {
      chosen = Math.random() < 0.3
        ? dynamicOpening
        : staticOpenings[Math.floor(Math.random() * staticOpenings.length)];
    }

    bubbles.showBubble(chosen.zh, 12000);
    if (voiceEnabled) {
      void speakText(chosen.ja, "Proud");
    }
  };

  useEffect(() => {
    const intervalMinutes = runtimeConfig?.companion.roast.interval_minutes ?? 0;
    if (!runtimeConfig?.companion.proactive_companion || intervalMinutes <= 0 || showPlatform) return;
    const timer = window.setInterval(() => {
      if (submissionLocked || statusText !== "ready") return;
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
    }, intervalMinutes * 60_000);
    return () => window.clearInterval(timer);
  }, [runtimeConfig, submissionLocked, statusText, showPlatform]);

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
        setMascotMood(greeting.mood);
        setCurrentMood(greeting.mood);
        setMotionGroup(greeting.motion);
        bubbles.showBubble(greeting.zh, 8000);
        void playInteractiveVoice("idle");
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
