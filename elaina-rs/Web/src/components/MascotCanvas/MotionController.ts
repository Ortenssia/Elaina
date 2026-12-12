import { useCallback, useEffect, useRef } from "react";
import { classifyMouthVowel, type MouthSignal, type MouthVowel } from "../../Service/mouthSignal";
import type { EyeVariantKey, ManpuKind, StageCameraCue } from "./MascotDrawing";

export type AmbientPosture =
  | "idle_calm"
  | "focused_accompany"
  | "music_sway"
  | "late_night_drowsy"
  | "eyes_closed"
  | "listening"
  | "curiously_watching";

export interface ExpressionPose {
  browLeftY: number;
  browRightY: number;
  browLeftTilt: number;
  browRightTilt: number;
  eyeLeftOpen: number;
  eyeRightOpen: number;
}

const NORMAL_POSE: ExpressionPose = {
  browLeftY: 0, browRightY: 0, browLeftTilt: 0, browRightTilt: 0,
  eyeLeftOpen: 1, eyeRightOpen: 1,
};

// Expressive eyebrow & eye adjustments calibrated for readable Galgame silhouettes.
const EXPRESSIONS: Record<string, Partial<ExpressionPose>> = {
  Happy: { browLeftY: -0.022, browRightY: -0.022, eyeLeftOpen: 0.94, eyeRightOpen: 0.94 },
  Gentle: { browLeftY: -0.014, browRightY: -0.014, eyeLeftOpen: 0.92, eyeRightOpen: 0.92 },
  Proud: { browLeftY: -0.024, browRightY: -0.006, browLeftTilt: -0.095, eyeLeftOpen: 0.90 },
  Smug: { browLeftY: -0.028, browRightY: 0.008, browLeftTilt: -0.115, eyeLeftOpen: 0.82, eyeRightOpen: 0.86 },
  Teasing: { browLeftY: -0.026, browRightY: 0.006, browLeftTilt: -0.105, eyeLeftOpen: 0.84 },
  Deadpan: { browLeftY: 0.010, browRightY: 0.010, browLeftTilt: 0.032, browRightTilt: -0.032, eyeLeftOpen: 0.64, eyeRightOpen: 0.64 },
  Angry: { browLeftY: 0.018, browRightY: 0.018, browLeftTilt: 0.145, browRightTilt: -0.145, eyeLeftOpen: 0.88, eyeRightOpen: 0.88 },
  Annoyed: { browLeftY: 0.014, browRightY: 0.014, browLeftTilt: 0.095, browRightTilt: -0.095, eyeLeftOpen: 0.68, eyeRightOpen: 0.68 },
  Sigh: { browLeftY: -0.010, browRightY: -0.010, browLeftTilt: -0.075, browRightTilt: 0.075, eyeLeftOpen: 0.58, eyeRightOpen: 0.58 },
  Sad: { browLeftY: -0.014, browRightY: -0.014, browLeftTilt: -0.115, browRightTilt: 0.115, eyeLeftOpen: 0.86, eyeRightOpen: 0.86 },
  Depressed: { browLeftY: 0.012, browRightY: 0.012, eyeLeftOpen: 0.76, eyeRightOpen: 0.76 },
  Sulking: { browLeftY: 0.012, browRightY: 0.012, eyeLeftOpen: 0.78, eyeRightOpen: 0.78 },
  Surprised: { browLeftY: -0.036, browRightY: -0.036, eyeLeftOpen: 1.06, eyeRightOpen: 1.06 },
  Embarrassed: { browLeftY: -0.012, browRightY: -0.012, browLeftTilt: -0.110, browRightTilt: 0.110, eyeLeftOpen: 0.88, eyeRightOpen: 0.88 },
  Confused: { browLeftY: -0.024, browRightY: 0.008, browLeftTilt: -0.090, eyeLeftOpen: 0.98, eyeRightOpen: 0.86 },
  Curious: { browLeftY: -0.026, browRightY: -0.016, eyeLeftOpen: 1.05, eyeRightOpen: 1.05 },
  Excited: { browLeftY: -0.030, browRightY: -0.030, eyeLeftOpen: 1.06, eyeRightOpen: 1.06 },
  Tired: { browLeftY: 0.012, browRightY: 0.012, eyeLeftOpen: 0.74, eyeRightOpen: 0.74 },
};
const POSE_KEYS = Object.keys(NORMAL_POSE) as (keyof ExpressionPose)[];
const EXPRESSION_POSES = Object.fromEntries(
  Object.entries(EXPRESSIONS).map(([name, change]) => [name, { ...NORMAL_POSE, ...change }]),
) as Record<string, ExpressionPose>;

const HAPPY_MOODS = new Set(["Happy", "Gentle", "Proud", "Smug", "Teasing", "Excited"]);

const MOUTH_SMILE_BY_MOOD: Record<string, number> = {
  Happy: 0.84,
  Gentle: 0.78,
  Proud: 0.74,
  Smug: 0.78,
  Teasing: 0.76,
  Excited: 0.86,
  Normal: 0.18,
  Curious: 0.20,
  Surprised: -0.05,
  Embarrassed: -0.18,
  Confused: -0.18,
  Sigh: -0.25,
  Deadpan: -0.32,
  Tired: -0.22,
  Sad: -0.58,
  Depressed: -0.62,
  Sulking: -0.56,
  Annoyed: -0.52,
  Angry: -0.72,
};

const MOUTH_FORM_BIAS_BY_MOOD: Record<string, number> = {
  Happy: 0.24,
  Gentle: 0.16,
  Proud: 0.18,
  Smug: 0.28,
  Teasing: 0.22,
  Excited: 0.26,
  Surprised: -0.48,
  Curious: -0.22,
  Sigh: -0.24,
  Deadpan: 0.08,
  Sulking: -0.30,
  Sad: -0.16,
};

export interface MoodInertiaState {
  activeMood: string;
  holdUntilSec: number;
  residualBlush: number;
  stageZoom: number;
  activeManpu: ManpuKind;
  manpuUntilSec: number;
  manpuStartedSec: number;
  lastIncomingMood: string;
  lastMotionGroup: string;
}

export function createInitialMoodInertiaState(mood = "Normal"): MoodInertiaState {
  return {
    activeMood: mood,
    holdUntilSec: 0,
    residualBlush: mood === "Embarrassed" ? 0.75 : 0,
    stageZoom: 1.0,
    activeManpu: "none",
    manpuUntilSec: 0,
    manpuStartedSec: 0,
    lastIncomingMood: mood,
    lastMotionGroup: "Idle",
  };
}

export function moodHoldDurationSec(mood: string): number {
  switch (mood) {
    case "Embarrassed":
      return 35;
    case "Deadpan":
    case "Annoyed":
      return 30;
    case "Smug":
      return 7.5;
    case "Proud":
    case "Teasing":
      return 25;
    case "Normal":
    case "":
      return 0;
    default:
      return 20;
  }
}

export function resolveEyeVariantForMood(mood: string): EyeVariantKey {
  switch (mood) {
    case "Deadpan":
    case "Annoyed":
    case "Sulking":
      return "jitome";
    case "Curious":
    case "Excited":
      return "starry";
    case "Embarrassed":
      return "avert";
    case "Smug":
      return "closed_smug";
    default:
      return "normal";
  }
}

export function resolvePoseGroupForMood(mood: string): string {
  switch (mood) {
    case "Smug":
    case "Proud":
      return "hips";
    case "Deadpan":
    case "Annoyed":
    case "Sulking":
      return "crossed";
    default:
      return "default";
  }
}

export function resolveManpuForMoodAndMotion(mood: string, motionGroup: string): ManpuKind {
  if (motionGroup === "action_puff_proud" || motionGroup === "smile_proud") return "sparkle";
  if (motionGroup === "action_sigh_sink" || motionGroup === "sigh") return "sweat_drop";
  if (motionGroup === "action_head_tilt" || motionGroup === "deadpan_tilt") return "dark_lines";
  switch (mood) {
    case "Smug":
    case "Proud":
    case "Curious":
    case "Excited":
      return "sparkle";
    case "Sigh":
    case "Annoyed":
    case "Embarrassed":
      return "sweat_drop";
    case "Deadpan":
    case "Depressed":
    case "Sulking":
      return "dark_lines";
    case "Angry":
      return "anger_vein";
    default:
      return "none";
  }
}

export function resolveCameraTargetZoom(cameraCue: StageCameraCue | undefined, mood: string): number {
  switch (cameraCue) {
    case "close_up":
      return 1.16;
    case "focus_speaker":
      return 1.06;
    case "wide":
      return 0.94;
    case "center":
    case "shake":
      return 1.0;
    default:
      return mood === "Curious" || mood === "Excited" ? 1.08 : 1.0;
  }
}

export function stepMoodInertia(
  state: MoodInertiaState,
  incomingMood: string,
  cameraCue: StageCameraCue | undefined,
  motionGroup: string,
  nowSec: number,
  deltaSec: number,
): MoodInertiaState {
  const dt = Math.max(0.001, Math.min(1.0, deltaSec));
  let activeMood = state.activeMood;
  let holdUntilSec = state.holdUntilSec;

  const normalizedIncoming = incomingMood || "Normal";
  if (normalizedIncoming !== state.lastIncomingMood) {
    if (normalizedIncoming !== "Normal") {
      activeMood = normalizedIncoming;
      holdUntilSec = nowSec + moodHoldDurationSec(normalizedIncoming);
    } else if (nowSec >= holdUntilSec) {
      activeMood = "Normal";
    }
  } else if (activeMood !== "Normal" && nowSec >= holdUntilSec) {
    activeMood = "Normal";
  }

  let residualBlush = state.residualBlush * Math.exp(-dt / 22.0);
  const blushTarget =
    activeMood === "Embarrassed"
      ? 0.75
      : activeMood === "Happy" || activeMood === "Gentle" || activeMood === "Teasing"
        ? 0.30
        : 0;
  if (blushTarget > residualBlush) {
    residualBlush += (blushTarget - residualBlush) * (1 - Math.exp(-dt / 0.25));
  }

  const targetZoom = resolveCameraTargetZoom(cameraCue, activeMood);
  const stageZoom = state.stageZoom + (targetZoom - state.stageZoom) * (1 - Math.exp(-dt / 0.28));

  let activeManpu = state.activeManpu;
  let manpuUntilSec = state.manpuUntilSec;
  let manpuStartedSec = state.manpuStartedSec;
  const moodChanged = normalizedIncoming !== state.lastIncomingMood && normalizedIncoming !== "Normal";
  const motionChanged = motionGroup !== state.lastMotionGroup && motionGroup !== "Idle";
  if (moodChanged || motionChanged) {
    const nextManpu = resolveManpuForMoodAndMotion(activeMood, motionGroup);
    if (nextManpu !== "none") {
      activeManpu = nextManpu;
      manpuStartedSec = nowSec;
      manpuUntilSec = nowSec + (nextManpu === "dark_lines" ? 4.5 : 2.8);
    }
  } else if (nowSec >= manpuUntilSec) {
    activeManpu = "none";
  }

  return {
    activeMood,
    holdUntilSec,
    residualBlush,
    stageZoom,
    activeManpu,
    manpuUntilSec,
    manpuStartedSec,
    lastIncomingMood: normalizedIncoming,
    lastMotionGroup: motionGroup,
  };
}

interface TextSyllable {
  open: number;
  form: number;
  duration: number;
}

const PAUSE_PUNCTUATION = /[，。！？、；：…,.!?;:~～—\-\n]/;

function buildTextSyllables(deltaText: string): TextSyllable[] {
  const result: TextSyllable[] = [];
  const trimmed = deltaText.trim();
  if (!trimmed) return result;
  let totalDuration = 0;
  for (const ch of trimmed) {
    if (totalDuration >= 4.2) break;
    if (/\s/.test(ch)) continue;
    if (PAUSE_PUNCTUATION.test(ch)) {
      const pauseDur = /[。！？!?.…]/.test(ch) ? 0.22 : 0.13;
      result.push({ open: 0, form: 0, duration: pauseDur });
      totalDuration += pauseDur;
      continue;
    }
    const code = ch.codePointAt(0) ?? 0;
    const lower = ch.toLowerCase();
    let form = 0;
    let open = 0.44;
    if (lower === "o" || lower === "u" || ch === "お" || ch === "う" || ch === "哦" || ch === "唔") {
      form = -0.68;
      open = lower === "u" || ch === "う" ? 0.30 : 0.48;
    } else if (lower === "i" || lower === "e" || ch === "い" || ch === "え" || ch === "咦" || ch === "呢") {
      form = 0.62;
      open = lower === "i" || ch === "い" ? 0.28 : 0.42;
    } else if (lower === "a" || ch === "あ" || ch === "啊" || ch === "哈") {
      form = 0.04;
      open = 0.56;
    } else {
      // Crisp, light anime kuchi-paku vowel variation across CJK/kana/latin characters
      const bucket = code % 5;
      if (bucket === 0) { open = 0.52; form = 0.02; }       // a
      else if (bucket === 1) { open = 0.30; form = 0.58; }  // i
      else if (bucket === 2) { open = 0.28; form = -0.56; } // u
      else if (bucket === 3) { open = 0.42; form = 0.44; }  // e
      else { open = 0.46; form = -0.52; }                   // o
    }
    const dur = 0.105 + (code % 3) * 0.015;
    result.push({ open, form, duration: dur });
    totalDuration += dur;
  }
  return result;
}

type IdleBeatKind =
  | "none"
  | "head_tilt_curious"
  | "gentle_sigh_settle"
  | "look_around_glance"
  | "happy_sway_hum"
  | "arm_adjust"
  | "wink_tease";

interface IdleBeatState {
  kind: IdleBeatKind;
  startAt: number;
  duration: number;
  nextAt: number;
  dir: number; // -1 or +1 for natural directional variety
  lastKind: IdleBeatKind;
}

export function expressionPoseForMood(mood: string): ExpressionPose {
  return EXPRESSION_POSES[mood] ?? NORMAL_POSE;
}

/** Organic human breath curve: smooth 38% inhale, brief soft crest, slow 52% exhale. */
function organicBreathWave(phase01: number): number {
  const u = ((phase01 % 1) + 1) % 1;
  if (u < 0.38) {
    const t = u / 0.38;
    return 0.5 - 0.5 * Math.cos(Math.PI * Math.pow(t, 0.92));
  }
  if (u < 0.48) {
    const t = (u - 0.38) / 0.10;
    return 1.0 - 0.04 * (t * t);
  }
  const t = (u - 0.48) / 0.52;
  const eased = 0.5 + 0.5 * Math.cos(Math.PI * Math.pow(t, 0.88));
  return 0.96 * eased;
}

/** Smooth bell envelope: 0 -> 1 plateau -> 0 without sharp corners. */
function smoothBell(progress01: number, attack = 0.24, release = 0.28): number {
  const p = Math.max(0, Math.min(1, progress01));
  if (p < attack) {
    const t = p / attack;
    return t * t * (3 - 2 * t);
  }
  if (p > 1 - release) {
    const t = (1 - p) / release;
    return t * t * (3 - 2 * t);
  }
  return 1;
}

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

function pickNextIdleBeat(posture: AmbientPosture, mood: string, lastKind: IdleBeatKind): { kind: IdleBeatKind; duration: number } {
  let pool: Array<{ kind: IdleBeatKind; duration: number }> = [
    { kind: "head_tilt_curious", duration: 3.2 },
    { kind: "gentle_sigh_settle", duration: 3.6 },
    { kind: "look_around_glance", duration: 3.8 },
    { kind: "happy_sway_hum", duration: 4.2 },
    { kind: "arm_adjust", duration: 2.9 },
    { kind: "wink_tease", duration: 1.9 },
  ];

  if (posture === "late_night_drowsy") {
    pool = [
      { kind: "gentle_sigh_settle", duration: 4.0 },
      { kind: "head_tilt_curious", duration: 3.6 },
    ];
  } else if (posture === "focused_accompany") {
    pool = [
      { kind: "head_tilt_curious", duration: 3.2 },
      { kind: "gentle_sigh_settle", duration: 3.5 },
      { kind: "arm_adjust", duration: 2.8 },
    ];
  } else if (HAPPY_MOODS.has(mood)) {
    pool.push({ kind: "wink_tease", duration: 1.9 }, { kind: "happy_sway_hum", duration: 4.2 });
  }

  const filtered = pool.filter((item) => item.kind !== lastKind);
  const candidates = filtered.length > 0 ? filtered : pool;
  return candidates[Math.floor(Math.random() * candidates.length)];
}

export function useMascotMotion(
  mouthSignal: MouthSignal,
  mood: string,
  motionGroup: string,
  ambientPosture: AmbientPosture = "idle_calm",
  speechText = "",
  cameraCue: StageCameraCue = "center",
) {
  const tiltRef = useRef({ x: 0, y: 0 });
  const targetTiltRef = useRef({ x: 0, y: 0 });
  const gazeRef = useRef({ x: 0, y: 0 });
  const gazeFixationRef = useRef({ x: 0, y: 0, nextAt: Date.now() / 1000 + 2.0 });
  const moodRef = useRef(mood);
  moodRef.current = mood;
  const cameraCueRef = useRef<StageCameraCue>(cameraCue);
  cameraCueRef.current = cameraCue;
  const moodInertiaRef = useRef<MoodInertiaState>(createInitialMoodInertiaState(mood));
  const postureRef = useRef<AmbientPosture>(ambientPosture);
  postureRef.current = ambientPosture;
  const expressionRef = useRef<ExpressionPose>({ ...expressionPoseForMood(mood) });
  const lastFrameRef = useRef(Date.now() / 1000);
  const isMouseOverMascotRef = useRef(false);
  const breathProgressRef = useRef(Math.random());
  const mouthVisualRef = useRef(0);
  const mouthFormRef = useRef(0);
  const mouthSmileRef = useRef(MOUTH_SMILE_BY_MOOD[mood] ?? 0.18);
  const speechEnergyRef = useRef(0);

  // Silent text-pace lip-sync fallback when TTS audio is muted/unavailable
  const prevSpeechTextRef = useRef(speechText);
  const textLipSyncRef = useRef<{
    syllables: TextSyllable[];
    cursor: number;
    elapsedInSyllable: number;
  }>({ syllables: [], cursor: 0, elapsedInSyllable: 0 });

  useEffect(() => {
    const prev = prevSpeechTextRef.current;
    prevSpeechTextRef.current = speechText;
    if (!speechText) {
      textLipSyncRef.current = { syllables: [], cursor: 0, elapsedInSyllable: 0 };
      return;
    }
    if (speechText === prev) return;
    const isAppend = prev.length > 0 && speechText.startsWith(prev);
    const deltaText = isAppend ? speechText.slice(prev.length) : speechText;
    const nextSyllables = buildTextSyllables(deltaText);
    if (nextSyllables.length === 0) return;
    if (isAppend) {
      const queue = textLipSyncRef.current;
      const remaining = queue.syllables.slice(queue.cursor);
      const merged = remaining.concat(nextSyllables).slice(0, 36);
      textLipSyncRef.current = {
        syllables: merged,
        cursor: 0,
        elapsedInSyllable: remaining.length > 0 ? queue.elapsedInSyllable : 0,
      };
    } else {
      textLipSyncRef.current = {
        syllables: nextSyllables,
        cursor: 0,
        elapsedInSyllable: 0,
      };
    }
  }, [speechText]);

  // Full-rig hierarchical kinematics & second-order springs
  const headAngleRef = useRef(0);
  const prevHeadAngleRef = useRef(0);
  const bodyAngleRef = useRef(0);
  const prevBodyAngleRef = useRef(0);
  const headTurnXRef = useRef(0);
  const headTurnYRef = useRef(0);
  const armLeftRef = useRef(0);
  const armRightRef = useRef(0);
  const objectAngleRef = useRef(0);
  const hairSpringRef = useRef({ x: 0, v: 0 });
  const skirtSpringRef = useRef({ x: 0, v: 0 });
  const cloakSpringRef = useRef({ x: 0, v: 0 });
  const ribbonSpringRef = useRef({ x: 0, v: 0 });
  const eyeCloseBlendRef = useRef(ambientPosture === "eyes_closed" ? 1 : 0);
  const happyArcBlendRef = useRef(HAPPY_MOODS.has(mood) ? 0.65 : 0);

  // Autonomous idle life-beat choreographer (first beat starts soon so character feels immediately alive)
  const idleBeatRef = useRef<IdleBeatState>({
    kind: "none",
    startAt: 0,
    duration: 3.0,
    nextAt: Date.now() / 1000 + 2.2 + Math.random() * 2.0,
    dir: Math.random() < 0.5 ? -1 : 1,
    lastKind: "none",
  });

  // One-shot interaction motion states
  const motionStartRef = useRef(Date.now() / 1000);
  const motionDurationRef = useRef(0.9);
  const activeMotionRef = useRef("Idle");

  // Natural asymmetric blink (fast close ~65ms, gentle open ~115ms)
  const blinkStartRef = useRef(0);
  const blinkDurationRef = useRef(0.18);
  const blinkNextAtRef = useRef(Date.now() / 1000 + Math.random() * 2.4 + 1.8);

  useEffect(() => {
    const handleMouseMove = (e: MouseEvent) => {
      const maxDist = 360;
      const dx = e.clientX - window.innerWidth / 2;
      const dy = e.clientY - window.innerHeight / 2;
      targetTiltRef.current = {
        x: clamp((dx / maxDist) * 24, -24, 24),
        y: clamp((dy / maxDist) * 18, -18, 18),
      };
    };
    window.addEventListener("mousemove", handleMouseMove);
    return () => window.removeEventListener("mousemove", handleMouseMove);
  }, []);

  useEffect(() => {
    const base = motionGroup.split("#")[0] || "Idle";
    activeMotionRef.current = base;
    motionStartRef.current = Date.now() / 1000;
    if (base === "Tap") {
      motionDurationRef.current = 0.82;
    } else if (base === "touch_head_rub") {
      motionDurationRef.current = 1.38;
      hairSpringRef.current.v += 0.38;
    } else if (base === "touch_head") {
      motionDurationRef.current = 0.96;
      hairSpringRef.current.v += 0.30;
    } else if (base === "touch_cheek") {
      motionDurationRef.current = 1.02;
      hairSpringRef.current.v -= 0.46;
    } else if (base === "touch_chest") {
      motionDurationRef.current = 1.18;
      hairSpringRef.current.v += 0.74;
      ribbonSpringRef.current.v += 0.68;
      skirtSpringRef.current.v -= 0.38;
      cloakSpringRef.current.v -= 0.48;
    } else if (base === "touch_skirt") {
      motionDurationRef.current = 1.12;
      skirtSpringRef.current.v += 0.86;
      cloakSpringRef.current.v += 0.96;
      hairSpringRef.current.v -= 0.42;
    } else if (base === "touch_hand") {
      motionDurationRef.current = 1.00;
      hairSpringRef.current.v += 0.18;
    } else if (base === "touch_thigh" || base === "touch_foot") {
      motionDurationRef.current = 0.96;
      skirtSpringRef.current.v -= 0.62;
      cloakSpringRef.current.v -= 0.78;
      hairSpringRef.current.v += 0.50;
    } else if (base.startsWith("action_")) {
      motionDurationRef.current = 1.25;
    } else {
      motionDurationRef.current = 0.9;
    }
  }, [motionGroup]);

  const updateMotion = useCallback(() => {
    const now = Date.now() / 1000;
    const delta = Math.min(0.05, Math.max(0.001, now - lastFrameRef.current));
    lastFrameRef.current = now;

    const posture = postureRef.current;
    moodInertiaRef.current = stepMoodInertia(
      moodInertiaRef.current,
      moodRef.current,
      cameraCueRef.current,
      activeMotionRef.current,
      now,
      delta,
    );
    const currentMood = moodInertiaRef.current.activeMood;

    // Smooth mouth amplitude, spectral vowel form & silent text-pace fallback
    const rawShape = mouthSignal.readShape?.();
    const playbackActive = mouthSignal.readPlaybackState?.()?.active === true;
    const audioMouth = rawShape ? rawShape.open : mouthSignal.read();
    const audioForm = rawShape ? rawShape.form : 0;
    const audioAuthoritative = playbackActive || audioMouth > 0.02;

    let textMouth = 0;
    let textForm = 0;
    if (audioAuthoritative) {
      // Real audio lip-sync always takes 100% priority over silent text cadence.
      textLipSyncRef.current = { syllables: [], cursor: 0, elapsedInSyllable: 0 };
    } else {
      const queue = textLipSyncRef.current;
      if (queue.cursor < queue.syllables.length) {
        queue.elapsedInSyllable += delta;
        while (
          queue.cursor < queue.syllables.length
          && queue.elapsedInSyllable >= queue.syllables[queue.cursor].duration
        ) {
          queue.elapsedInSyllable -= queue.syllables[queue.cursor].duration;
          queue.cursor += 1;
        }
        if (queue.cursor < queue.syllables.length) {
          const syl = queue.syllables[queue.cursor];
          const p = clamp(queue.elapsedInSyllable / Math.max(syl.duration, 0.01), 0, 1);
          // Crisp anime kuchi-paku pulse: cleanly closes between syllables instead of floating half-open
          const env = Math.pow(Math.sin(Math.PI * p), 1.35);
          textMouth = syl.open * env;
          textForm = syl.form;
        } else {
          queue.syllables = [];
          queue.cursor = 0;
          queue.elapsedInSyllable = 0;
        }
      }
    }

    const audioMouthDainty = audioMouth > 0.015
      ? clamp(Math.pow(audioMouth, 0.86) * 0.90, 0, 0.92)
      : 0;
    const activeSpeechMouth = audioAuthoritative ? audioMouthDainty : textMouth;
    const activeSpeechForm = audioAuthoritative ? audioForm : textForm;

    const targetSpeechEnergy = activeSpeechMouth > 0.04 ? clamp(0.35 + activeSpeechMouth * 0.95, 0, 1) : 0;
    const speechTau = targetSpeechEnergy > speechEnergyRef.current ? 0.14 : 0.55;
    speechEnergyRef.current += (targetSpeechEnergy - speechEnergyRef.current) * (1 - Math.exp(-delta / speechTau));
    const speechEnergy = speechEnergyRef.current;

    // One-shot interaction gesture
    const elapsed = now - motionStartRef.current;
    const motionActive = elapsed >= 0 && elapsed < motionDurationRef.current && activeMotionRef.current !== "Idle";

    // Autonomous Idle Life-Beat progression
    const beat = idleBeatRef.current;
    if (posture === "eyes_closed" || motionActive || speechEnergy > 0.25) {
      if (beat.kind !== "none") {
        beat.kind = "none";
        beat.nextAt = now + 3.8 + Math.random() * 3.5;
      }
    } else if (beat.kind === "none" && now >= beat.nextAt) {
      const next = pickNextIdleBeat(posture, currentMood, beat.lastKind);
      beat.kind = next.kind;
      beat.startAt = now;
      beat.duration = next.duration;
      beat.dir = Math.random() < 0.5 ? -1 : 1;
      beat.lastKind = next.kind;
    }

    let beatEnv = 0;
    let beatProgress = 0;
    let beatActive = false;
    if (beat.kind !== "none") {
      beatProgress = (now - beat.startAt) / Math.max(beat.duration, 0.1);
      if (beatProgress >= 1) {
        beat.kind = "none";
        beat.nextAt = now + 4.2 + Math.random() * 4.4;
      } else {
        beatActive = true;
        beatEnv = smoothBell(beatProgress);
      }
    }

    // Autonomous beat contributions
    let beatHeadAngle = 0;
    let beatBodyAngle = 0;
    let beatHeadY = 0;
    let beatTurnX = 0;
    let beatTurnY = 0;
    let beatBreathBoost = 0;
    let beatArmLeft = 0;
    let beatArmRight = 0;
    let beatBrowLeftY = 0;
    let beatBrowRightY = 0;
    let beatWinkLeft = 0;
    let beatEyeSoftClose = 0;
    let beatHappyArc = 0;

    if (beatActive) {
      const d = beat.dir;
      switch (beat.kind) {
        case "head_tilt_curious":
          beatHeadAngle = d * 0.068 * beatEnv;
          beatBodyAngle = d * 0.015 * beatEnv;
          beatTurnX = d * 0.52 * beatEnv;
          beatTurnY = -0.18 * beatEnv;
          beatBrowLeftY = (d > 0 ? -0.012 : -0.005) * beatEnv;
          beatBrowRightY = (d < 0 ? -0.012 : -0.005) * beatEnv;
          beatArmLeft = -d * 0.032 * beatEnv;
          beatArmRight = d * 0.022 * beatEnv;
          break;
        case "gentle_sigh_settle": {
          const inhale = Math.sin(Math.PI * Math.min(1, beatProgress * 1.35));
          const exhale = Math.max(0, Math.sin(Math.PI * Math.max(0, (beatProgress - 0.35) / 0.65)));
          beatBreathBoost = 0.55 * inhale;
          beatHeadY = -1.6 * inhale + 2.2 * exhale;
          beatHeadAngle = d * 0.028 * exhale;
          beatTurnY = 0.24 * exhale;
          beatEyeSoftClose = 0.52 * exhale;
          beatHappyArc = 0.45 * exhale;
          beatArmLeft = -0.026 * inhale + 0.014 * exhale;
          beatArmRight = 0.026 * inhale - 0.014 * exhale;
          break;
        }
        case "look_around_glance": {
          const sweep = Math.sin(Math.PI * 2 * beatProgress) * beatEnv;
          beatTurnX = d * 0.85 * sweep;
          beatTurnY = -0.22 * Math.sin(Math.PI * beatProgress) * beatEnv;
          beatHeadAngle = d * 0.046 * sweep;
          beatBodyAngle = d * 0.012 * sweep;
          beatArmLeft = d * 0.024 * sweep;
          beatArmRight = d * 0.020 * sweep;
          break;
        }
        case "happy_sway_hum": {
          const wave = Math.sin(Math.PI * 4 * beatProgress) * beatEnv;
          const waveLag = Math.sin(Math.PI * 4 * beatProgress - 0.45) * beatEnv;
          beatBodyAngle = 0.018 * wave;
          beatHeadAngle = 0.048 * waveLag;
          beatHeadY = -1.4 * Math.abs(wave);
          beatTurnX = 0.32 * waveLag;
          beatArmLeft = -0.044 * wave;
          beatArmRight = -0.044 * wave;
          beatBrowLeftY = -0.008 * beatEnv;
          beatBrowRightY = -0.008 * beatEnv;
          beatHappyArc = 0.65 * beatEnv;
          break;
        }
        case "arm_adjust": {
          const lift = Math.sin(Math.PI * beatProgress) * beatEnv;
          beatArmLeft = d > 0 ? -0.062 * lift : 0.022 * lift;
          beatArmRight = d > 0 ? -0.022 * lift : 0.062 * lift;
          beatHeadAngle = d * 0.032 * lift;
          beatTurnX = d * 0.36 * lift;
          beatBodyAngle = -d * 0.009 * lift;
          break;
        }
        case "wink_tease": {
          const winkCurve = smoothBell(beatProgress, 0.22, 0.30);
          beatWinkLeft = winkCurve;
          beatHappyArc = winkCurve;
          beatHeadAngle = -0.056 * winkCurve;
          beatTurnX = -0.28 * winkCurve;
          beatBrowLeftY = -0.012 * winkCurve;
          beatBrowRightY = -0.006 * winkCurve;
          beatArmLeft = -0.038 * winkCurve;
          beatArmRight = 0.028 * winkCurve;
          break;
        }
      }
    }

    // Expression pose blend (mood + posture + autonomous beat + speech brow emphasis)
    const exprBlend = 1 - Math.exp(-delta / 0.20);
    const baseExpression = expressionPoseForMood(currentMood);
    const browTalkLift = -speechEnergy * (0.009 + 0.006 * Math.sin(now * 6.4));
    const targetExpression: ExpressionPose = {
      browLeftY: baseExpression.browLeftY + beatBrowLeftY + browTalkLift,
      browRightY: baseExpression.browRightY + beatBrowRightY + browTalkLift * 0.9,
      browLeftTilt: baseExpression.browLeftTilt,
      browRightTilt: baseExpression.browRightTilt,
      eyeLeftOpen: posture === "late_night_drowsy"
        ? Math.min(baseExpression.eyeLeftOpen, 0.85)
        : baseExpression.eyeLeftOpen,
      eyeRightOpen: posture === "late_night_drowsy"
        ? Math.min(baseExpression.eyeRightOpen, 0.85)
        : baseExpression.eyeRightOpen,
    };
    const expression = expressionRef.current;
    let expressionActive = false;
    for (const key of POSE_KEYS) {
      const distance = targetExpression[key] - expression[key];
      if (Math.abs(distance) > 0.0015) expressionActive = true;
      expression[key] += distance * exprBlend;
    }

    // Smooth cursor follow when hovered
    const tiltBlend = 1 - Math.exp(-delta / 0.20);
    const targetX = isMouseOverMascotRef.current ? targetTiltRef.current.x : 0;
    const targetY = isMouseOverMascotRef.current ? targetTiltRef.current.y : 0;
    const tiltActive =
      Math.abs(targetX - tiltRef.current.x) > 0.04
      || Math.abs(targetY - tiltRef.current.y) > 0.04;
    tiltRef.current.x += (targetX - tiltRef.current.x) * tiltBlend;
    tiltRef.current.y += (targetY - tiltRef.current.y) * tiltBlend;

    // Natural fixation + micro-saccade gaze (eyes lead head turns slightly)
    if (now >= gazeFixationRef.current.nextAt) {
      const biasX =
        posture === "focused_accompany" ? -0.35
        : posture === "curiously_watching" ? -0.48
        : 0;
      const biasY =
        posture === "late_night_drowsy" ? 0.26
        : posture === "focused_accompany" ? 0.12
        : 0;
      gazeFixationRef.current = {
        x: clamp(biasX + (Math.random() - 0.5) * 0.58, -0.85, 0.85),
        y: clamp(biasY + (Math.random() - 0.5) * 0.34, -0.55, 0.55),
        nextAt: now + 1.8 + Math.random() * 2.4,
      };
    }
    const gazeTargetX =
      posture === "eyes_closed"
        ? 0
        : currentMood === "Embarrassed" && !isMouseOverMascotRef.current
          ? 0.65
          : isMouseOverMascotRef.current
            ? tiltRef.current.x / 20
            : beatActive && Math.abs(beatTurnX) > 0.05
              ? clamp(beatTurnX * 1.12, -0.9, 0.9)
              : gazeFixationRef.current.x;
    const gazeTargetY =
      posture === "eyes_closed"
        ? 0.14
        : currentMood === "Embarrassed" && !isMouseOverMascotRef.current
          ? 0.24
          : isMouseOverMascotRef.current
            ? tiltRef.current.y / 16
            : beatActive && Math.abs(beatTurnY) > 0.04
              ? clamp(beatTurnY * 1.1, -0.6, 0.6)
              : gazeFixationRef.current.y;
    const gazeBlend = 1 - Math.exp(-delta / 0.095);
    const gazeActive =
      Math.abs(gazeTargetX - gazeRef.current.x) > 0.015
      || Math.abs(gazeTargetY - gazeRef.current.y) > 0.015;
    gazeRef.current.x += (gazeTargetX - gazeRef.current.x) * gazeBlend;
    gazeRef.current.y += (gazeTargetY - gazeRef.current.y) * gazeBlend;

    // Organic asymmetric breath progression (with subtle sigh boost)
    const breathPeriod =
      posture === "late_night_drowsy" || posture === "eyes_closed" ? 5.2
      : posture === "focused_accompany" ? 4.4
      : 3.9;
    breathProgressRef.current = (breathProgressRef.current + delta / breathPeriod) % 1;
    const rawBreath = organicBreathWave(breathProgressRef.current);
    const breathExpand = clamp(rawBreath + beatBreathBoost, 0, 1.45);
    const breathOffset = (breathExpand - 0.5) * 1.5;

    // Smooth asymmetric blink + independent wink + eyes_closed blend
    let transientBlink = 0;
    if (posture !== "eyes_closed") {
      if (blinkStartRef.current === 0 && now >= blinkNextAtRef.current) {
        blinkStartRef.current = now;
        blinkDurationRef.current =
          posture === "late_night_drowsy" ? 0.25 + Math.random() * 0.06 : 0.17 + Math.random() * 0.04;
      }
      if (blinkStartRef.current > 0) {
        const progress = (now - blinkStartRef.current) / Math.max(blinkDurationRef.current, 0.01);
        if (progress < 1.0) {
          if (progress < 0.36) {
            transientBlink = Math.sin((progress / 0.36) * (Math.PI / 2));
          } else {
            const openP = (progress - 0.36) / 0.64;
            transientBlink = Math.cos(openP * (Math.PI / 2));
          }
        } else {
          blinkStartRef.current = 0;
          const doubleBlink = Math.random() < 0.16;
          blinkNextAtRef.current =
            now + (doubleBlink ? 0.18 + Math.random() * 0.1 : 2.6 + Math.random() * 3.0);
        }
      }
    }
    const targetClosed = posture === "eyes_closed" ? 1 : 0;
    eyeCloseBlendRef.current += (targetClosed - eyeCloseBlendRef.current) * (1 - Math.exp(-delta / 0.14));

    // One-shot interaction gestures (richer full-body + arm + happy-eye reactions)
    let gestureHeadAngle = 0;
    let gestureBodyAngle = 0;
    let gestureHeadY = 0;
    let gestureBodyY = 0;
    let gestureArmLeft = 0;
    let gestureArmRight = 0;
    let gestureHappySquint = 0;
    if (motionActive) {
      const progress = elapsed / Math.max(motionDurationRef.current, 0.01);
      const envelope = Math.sin(Math.PI * progress) * Math.exp(-progress * 0.95);
      const mg = activeMotionRef.current;
      if (mg === "Tap" || mg === "touch_head") {
        const press = progress < 0.3 ? Math.sin(Math.PI * (progress / 0.3)) : 0;
        gestureHeadY = 4.6 * press - 4.8 * envelope;
        gestureBodyY = 1.4 * press - 1.6 * envelope;
        gestureHeadAngle = 0.062 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureBodyAngle = 0.016 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureArmLeft = -0.056 * envelope;
        gestureArmRight = 0.056 * envelope;
        gestureHappySquint = 0.88 * Math.sin(Math.PI * progress);
      } else if (mg === "touch_head_rub") {
        const sway = Math.sin(Math.PI * 3 * progress) * envelope;
        gestureHeadY = 3.2 * Math.sin(Math.PI * progress) - 1.8 * Math.abs(sway);
        gestureHeadAngle = 0.088 * sway;
        gestureBodyAngle = 0.022 * sway;
        gestureArmLeft = -0.045 * envelope;
        gestureArmRight = 0.045 * envelope;
        gestureHappySquint = 0.94 * Math.sin(Math.PI * progress);
      } else if (mg === "touch_cheek") {
        const dodge = Math.sin(Math.PI * progress);
        gestureHeadAngle = -0.118 * dodge;
        gestureBodyAngle = -0.022 * envelope;
        gestureHeadY = -2.2 * envelope;
        gestureArmLeft = 0.048 * envelope;
        gestureArmRight = -0.030 * envelope;
      } else if (mg === "touch_chest") {
        const shudder = progress < 0.34 ? Math.sin(progress * Math.PI * 14) : 0;
        const recoil = Math.sin(Math.PI * Math.min(1, progress * 1.15));
        gestureBodyY = -7.8 * envelope + 2.8 * recoil;
        gestureHeadY = -9.2 * envelope + 3.4 * recoil;
        gestureHeadAngle = 0.095 * shudder - 0.052 * envelope;
        gestureBodyAngle = -0.032 * envelope;
        gestureArmLeft = 0.074 * recoil;
        gestureArmRight = -0.074 * recoil;
      } else if (mg === "touch_skirt") {
        const guard = Math.sin(Math.PI * progress);
        const shake = progress < 0.3 ? Math.sin(progress * Math.PI * 10) : 0;
        gestureBodyY = 5.4 * guard;
        gestureHeadY = 4.2 * guard;
        gestureBodyAngle = 0.036 * guard;
        gestureHeadAngle = -0.072 * guard + 0.050 * shake;
        gestureArmLeft = 0.068 * guard;
        gestureArmRight = -0.068 * guard;
      } else if (mg === "touch_hand") {
        const lift = Math.sin(Math.PI * progress);
        gestureHeadY = 2.4 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureHeadAngle = 0.056 * lift;
        gestureBodyAngle = 0.018 * lift;
        gestureArmLeft = -0.072 * lift;
        gestureArmRight = 0.042 * lift;
        gestureHappySquint = 0.48 * lift;
      } else if (mg === "touch_thigh" || mg === "touch_foot") {
        const hop = Math.sin(Math.PI * Math.min(1, progress * 1.4));
        gestureBodyY = -8.5 * hop * envelope;
        gestureHeadY = -10.5 * hop * envelope;
        gestureHeadAngle = 0.082 * Math.sin(Math.PI * 2.5 * progress) * envelope;
        gestureBodyAngle = -0.024 * hop;
        gestureArmLeft = -0.058 * hop;
        gestureArmRight = 0.058 * hop;
      } else if (mg === "Flick" || mg.startsWith("action_shake")) {
        gestureHeadAngle = 0.064 * Math.sin(Math.PI * 3 * progress) * envelope;
        gestureArmLeft = -0.032 * Math.sin(Math.PI * 3 * progress) * envelope;
        gestureArmRight = -0.032 * Math.sin(Math.PI * 3 * progress) * envelope;
      } else if (mg.startsWith("action_nod")) {
        gestureHeadY = 3.6 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureHeadAngle = 0.028 * Math.sin(Math.PI * 2 * progress) * envelope;
      } else if (mg === "action_puff_proud" || mg === "smile_proud") {
        gestureHeadY = -9.0 * envelope;
        gestureBodyY = -4.5 * envelope;
        gestureHeadAngle = 0.070 * envelope;
        gestureArmLeft = -0.072 * envelope;
        gestureArmRight = 0.072 * envelope;
        gestureHappySquint = 0.92 * envelope;
      } else if (mg === "action_head_tilt" || mg === "deadpan_tilt") {
        gestureHeadAngle = 0.148 * Math.sin(Math.PI * Math.min(1, progress * 1.1));
        gestureBodyAngle = 0.020 * envelope;
      } else if (mg === "action_sigh_sink" || mg === "sigh") {
        const inhale = Math.sin(Math.PI * Math.min(1, progress * 2.2)) * (progress < 0.4 ? 1 : 0);
        const sink = progress >= 0.3 ? Math.sin(Math.PI * ((progress - 0.3) / 0.7)) : 0;
        gestureHeadY = -3.0 * inhale + 12.0 * sink;
        gestureBodyY = -1.2 * inhale + 5.5 * sink;
        gestureHeadAngle = 0.042 * sink;
        gestureHappySquint = 0.65 * sink;
      } else if (mg === "action_flinch" || mg === "flustered") {
        const shudder = progress < 0.28 ? Math.sin(progress * Math.PI * 12) : 0;
        gestureBodyY = 3.2 * envelope;
        gestureHeadY = 4.0 * envelope;
        gestureHeadAngle = 0.055 * shudder;
        gestureArmLeft = 0.055 * envelope;
        gestureArmRight = -0.055 * envelope;
      } else if (mg === "action_closeup_lean" || mg === "curious_lean") {
        gestureHeadY = -3.5 * envelope;
        gestureHeadAngle = -0.055 * envelope;
      } else if (mg.startsWith("action_wave")) {
        gestureHeadAngle = 0.048 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureHeadY = -2.0 * envelope;
        gestureArmLeft = -0.068 * Math.sin(Math.PI * 3 * progress) * envelope;
        gestureArmRight = 0.045 * envelope;
        gestureHappySquint = 0.55 * envelope;
      } else {
        gestureHeadY = -1.6 * envelope;
        gestureArmLeft = -0.025 * envelope;
        gestureArmRight = 0.025 * envelope;
      }
    }

    const blinkRight = clamp(Math.max(transientBlink, eyeCloseBlendRef.current, beatEyeSoftClose, gestureHappySquint), 0, 1);
    const blinkLeft = clamp(Math.max(blinkRight, beatWinkLeft), 0, 1);
    const blinkClose = Math.max(blinkLeft, blinkRight);

    const targetHappyArc =
      posture === "eyes_closed" || posture === "late_night_drowsy"
        ? 0
        : Math.max(HAPPY_MOODS.has(currentMood) ? 0.85 : 0, beatHappyArc, gestureHappySquint > 0.1 ? 1 : 0);
    happyArcBlendRef.current += (targetHappyArc - happyArcBlendRef.current) * (1 - Math.exp(-delta / 0.18));

    // Speech-driven conversational gestures
    const talkHeadAngle = speechEnergy * (0.036 * Math.sin(now * 3.1) + 0.018 * Math.sin(now * 5.3));
    const talkHeadY = speechEnergy * (1.8 * Math.sin(now * 6.2));
    const talkBodyAngle = speechEnergy * (0.009 * Math.sin(now * 2.4 - 0.4));
    const talkArmLeft = speechEnergy * (-0.042 * Math.sin(now * 2.8) - 0.018 * Math.sin(now * 4.7));
    const talkArmRight = speechEnergy * (0.038 * Math.sin(now * 2.8 + 0.8) + 0.015 * Math.sin(now * 4.3));

    // Continuous posture + ambient sway + autonomous beats + speech + gestures
    let targetHeadAngle = (tiltRef.current.x / 24) * 0.048 + gestureHeadAngle + beatHeadAngle + talkHeadAngle;
    let targetBodyAngle = (tiltRef.current.x / 24) * 0.012 + gestureBodyAngle + beatBodyAngle + talkBodyAngle;
    let headY = gestureHeadY + beatHeadY + talkHeadY;
    const bodyY = gestureBodyY;

    if (posture === "music_sway") {
      targetHeadAngle += 0.046 * Math.sin(now * 2.0);
      targetBodyAngle += 0.014 * Math.sin(now * 2.0 - 0.35);
      headY += 1.2 * Math.sin(now * 4.0);
    } else if (posture === "late_night_drowsy") {
      targetHeadAngle += 0.024 * Math.sin(now * 0.55);
      headY += 1.8 + 0.7 * Math.sin(now * 0.6);
    } else if (posture === "curiously_watching") {
      targetHeadAngle += -0.042 + 0.012 * Math.sin(now * 0.9);
    } else if (posture === "focused_accompany") {
      targetHeadAngle += -0.018 + 0.008 * Math.sin(now * 0.5);
    } else {
      targetHeadAngle += 0.020 * Math.sin(now * 0.68) + 0.009 * Math.sin(now * 1.19);
      targetBodyAngle += 0.007 * Math.sin(now * 0.48) + 0.003 * Math.sin(now * 0.87);
    }

    const headBlend = 1 - Math.exp(-delta / 0.18);
    prevHeadAngleRef.current = headAngleRef.current;
    prevBodyAngleRef.current = bodyAngleRef.current;
    headAngleRef.current += (targetHeadAngle - headAngleRef.current) * headBlend;
    bodyAngleRef.current += (targetBodyAngle - bodyAngleRef.current) * headBlend;

    // 2.5D head turn illusion (follows gaze, cursor, and autonomous beats smoothly)
    const targetTurnX = isMouseOverMascotRef.current
      ? clamp(tiltRef.current.x / 24, -1, 1)
      : clamp(beatTurnX + gazeRef.current.x * 0.42 + speechEnergy * 0.22 * Math.sin(now * 2.1), -1, 1);
    const targetTurnY = isMouseOverMascotRef.current
      ? clamp(tiltRef.current.y / 18, -1, 1)
      : clamp(beatTurnY + gazeRef.current.y * 0.36 + speechEnergy * 0.14 * Math.sin(now * 4.8), -1, 1);
    const turnBlend = 1 - Math.exp(-delta / 0.22);
    headTurnXRef.current += (targetTurnX - headTurnXRef.current) * turnBlend;
    headTurnYRef.current += (targetTurnY - headTurnYRef.current) * turnBlend;

    // Shoulder-pivoted asymmetric arm kinematics (breathing + idle sway + beats + speech + gestures)
    const breathShoulder = (breathExpand - 0.5) * 0.016;
    const idleArmLeft = -0.016 * Math.sin(now * 0.72 + 0.3) - breathShoulder;
    const idleArmRight = 0.015 * Math.sin(now * 0.64 + 1.5) + breathShoulder;
    const targetArmLeft = clamp(idleArmLeft + beatArmLeft + talkArmLeft + gestureArmLeft, -0.075, 0.075);
    const targetArmRight = clamp(idleArmRight + beatArmRight + talkArmRight + gestureArmRight, -0.075, 0.075);
    const armBlend = 1 - Math.exp(-delta / 0.19);
    armLeftRef.current += (targetArmLeft - armLeftRef.current) * armBlend;
    armRightRef.current += (targetArmRight - armRightRef.current) * armBlend;

    // Second-order spring-damper physics for hair secondary motion
    const headAngVel = (headAngleRef.current - prevHeadAngleRef.current) / delta;
    const breeze =
      0.011 * Math.sin(now * 1.12)
      + 0.0055 * Math.sin(now * 2.15 + 0.9)
      + 0.003 * Math.sin(now * 0.47 + 2.1);
    const hairTarget = -headAngleRef.current * 0.48 - headAngVel * 0.045 + breeze;
    const hairAcc = (hairTarget - hairSpringRef.current.x) * 34 - hairSpringRef.current.v * 7.6;
    hairSpringRef.current.v += hairAcc * delta;
    hairSpringRef.current.x += hairSpringRef.current.v * delta;

    // Second-order spring-damper physics for skirt, heavy cloak, light ribbons & held props
    const bodyAngVel = (bodyAngleRef.current - prevBodyAngleRef.current) / delta;
    const skirtTarget = -bodyAngleRef.current * 0.55 - bodyAngVel * 0.06 + breeze * 0.85;
    const skirtAcc = (skirtTarget - skirtSpringRef.current.x) * 26 - skirtSpringRef.current.v * 6.2;
    skirtSpringRef.current.v += skirtAcc * delta;
    skirtSpringRef.current.x += skirtSpringRef.current.v * delta;

    const cloakBreeze =
      0.016 * Math.sin(now * 0.78 - 0.4)
      + 0.0085 * Math.sin(now * 1.54 + 0.6)
      + 0.004 * Math.sin(now * 0.36 + 1.8);
    const cloakTarget = -bodyAngleRef.current * 0.72 - bodyAngVel * 0.085 + cloakBreeze;
    const cloakAcc = (cloakTarget - cloakSpringRef.current.x) * 16.5 - cloakSpringRef.current.v * 4.4;
    cloakSpringRef.current.v += cloakAcc * delta;
    cloakSpringRef.current.x += cloakSpringRef.current.v * delta;

    const fastBreeze = 0.013 * Math.sin(now * 1.75 + 0.5) + 0.0065 * Math.sin(now * 3.1 + 1.2);
    const ribbonTarget = -headAngleRef.current * 0.58 - headAngVel * 0.065 + fastBreeze;
    const ribbonAcc = (ribbonTarget - ribbonSpringRef.current.x) * 44 - ribbonSpringRef.current.v * 6.4;
    ribbonSpringRef.current.v += ribbonAcc * delta;
    ribbonSpringRef.current.x += ribbonSpringRef.current.v * delta;

    const targetObjAngle = clamp(skirtSpringRef.current.x * 0.95 + bodyAngleRef.current * 0.35, -0.045, 0.045);
    objectAngleRef.current += (targetObjAngle - objectAngleRef.current) * (1 - Math.exp(-delta / 0.24));

    // Final blended mouth pose: snappy when driven by live audio; smooth pulse for muted text fallback
    const targetMouthOpen = clamp(activeSpeechMouth, 0, 0.92);
    const mouthTau = audioAuthoritative
      ? (targetMouthOpen > mouthVisualRef.current ? 0.014 : 0.030)
      : (targetMouthOpen > mouthVisualRef.current ? 0.034 : 0.064);
    const mouthBlend = 1 - Math.exp(-delta / mouthTau);
    mouthVisualRef.current += (targetMouthOpen - mouthVisualRef.current) * mouthBlend;

    const moodFormBias = MOUTH_FORM_BIAS_BY_MOOD[currentMood] ?? 0;
    const targetMouthForm = activeSpeechMouth > 0.03
      ? clamp(activeSpeechForm * 0.88 + moodFormBias * 0.20, -1, 1)
      : clamp(moodFormBias, -1, 1);
    const formTau = audioAuthoritative ? 0.032 : 0.070;
    mouthFormRef.current += (targetMouthForm - mouthFormRef.current) * (1 - Math.exp(-delta / formTau));

    const targetMouthSmile = clamp(
      (MOUTH_SMILE_BY_MOOD[currentMood] ?? 0.18) + (gestureHappySquint > 0.1 ? 0.45 : 0) + (beatHappyArc > 0.3 ? 0.22 : 0),
      -1,
      1,
    );
    mouthSmileRef.current += (targetMouthSmile - mouthSmileRef.current) * (1 - Math.exp(-delta / 0.18));

    const mouthOpen = mouthVisualRef.current;
    const mouthForm = mouthFormRef.current;
    const mouthSmile = mouthSmileRef.current;
    const mouthVowel: MouthVowel = classifyMouthVowel(mouthOpen, mouthForm);
    const mouthActive = targetMouthOpen > 0.02 || mouthOpen > 0.015;
    const inertia = moodInertiaRef.current;
    const manpuActive = inertia.activeManpu !== "none" && now < inertia.manpuUntilSec;
    const manpuProgress = manpuActive
      ? clamp((now - inertia.manpuStartedSec) / Math.max(0.1, inertia.manpuUntilSec - inertia.manpuStartedSec), 0, 1)
      : 0;
    const manpuAlpha = manpuActive ? smoothBell(manpuProgress, 0.14, 0.26) : 0;
    const cameraShakeActive = cameraCueRef.current === "shake" && motionActive;
    const stageShakeX = cameraShakeActive ? Math.sin(now * 58) * 4.5 : 0;
    const stageShakeY = cameraShakeActive ? Math.cos(now * 47) * 3.0 : 0;

    return {
      tilt: tiltRef.current,
      isMouseOverMascotRef,
      breathOffset,
      breathExpand,
      blinkClose,
      blinkLeft,
      blinkRight,
      happyEyeArc: happyArcBlendRef.current,
      headAngle: headAngleRef.current,
      bodyAngle: bodyAngleRef.current,
      headTurnX: headTurnXRef.current,
      headTurnY: headTurnYRef.current,
      armLeftAngle: armLeftRef.current,
      armRightAngle: armRightRef.current,
      skirtSway: clamp(skirtSpringRef.current.x, -0.032, 0.032),
      cloakSway: clamp(cloakSpringRef.current.x, -0.064, 0.064),
      ribbonSway: clamp(ribbonSpringRef.current.x, -0.078, 0.078),
      objectAngle: objectAngleRef.current,
      hairSwayFront: clamp(hairSpringRef.current.x * 0.78, -0.048, 0.048),
      hairSwayBack: clamp(hairSpringRef.current.x * 1.32, -0.072, 0.072),
      headY,
      bodyY,
      mouthVisual: mouthOpen,
      mouthOpen,
      mouthForm,
      mouthSmile,
      mouthVowel,
      gaze: gazeRef.current,
      expression,
      effectiveMood: currentMood,
      eyeVariant: resolveEyeVariantForMood(currentMood),
      activePoseGroup: resolvePoseGroupForMood(currentMood),
      blushIntensity: inertia.residualBlush,
      stageZoom: inertia.stageZoom,
      stageShakeX,
      stageShakeY,
      manpu: {
        kind: inertia.activeManpu,
        alpha: manpuAlpha,
        progress: manpuProgress,
      },
      highFrequency:
        tiltActive
        || gazeActive
        || expressionActive
        || motionActive
        || beatActive
        || manpuActive
        || Math.abs(inertia.stageZoom - resolveCameraTargetZoom(cameraCueRef.current, currentMood)) > 0.003
        || speechEnergy > 0.02
        || blinkStartRef.current > 0
        || Math.abs(targetClosed - eyeCloseBlendRef.current) > 0.01
        || mouthActive,
    };
  }, [mouthSignal]);

  return {
    updateMotion,
    tiltRef,
    isMouseOverMascotRef,
    mouthVisualRef,
  };
}
