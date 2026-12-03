import { useCallback, useEffect, useRef } from "react";
import { classifyMouthVowel, type MouthSignal, type MouthVowel } from "../../Service/mouthSignal";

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

// Bounded expressive eyebrow & eye adjustments so authored illustration proportions stay clean.
const EXPRESSIONS: Record<string, Partial<ExpressionPose>> = {
  Happy: { browLeftY: -0.015, browRightY: -0.015, eyeLeftOpen: 0.94, eyeRightOpen: 0.94 },
  Gentle: { browLeftY: -0.010, browRightY: -0.010, eyeLeftOpen: 0.94, eyeRightOpen: 0.94 },
  Proud: { browLeftY: -0.015, browRightY: -0.004, browLeftTilt: -0.055, eyeLeftOpen: 0.94 },
  Smug: { browLeftY: -0.016, browRightY: 0.004, browLeftTilt: -0.068, eyeLeftOpen: 0.90 },
  Teasing: { browLeftY: -0.017, browRightY: 0.004, browLeftTilt: -0.072, eyeLeftOpen: 0.88 },
  Angry: { browLeftY: 0.011, browRightY: 0.011, browLeftTilt: 0.105, browRightTilt: -0.105, eyeLeftOpen: 0.92, eyeRightOpen: 0.92 },
  Annoyed: { browLeftY: 0.009, browRightY: 0.009, browLeftTilt: 0.065, browRightTilt: -0.065, eyeLeftOpen: 0.90, eyeRightOpen: 0.90 },
  Sad: { browLeftY: -0.010, browRightY: -0.010, browLeftTilt: -0.085, browRightTilt: 0.085, eyeLeftOpen: 0.91, eyeRightOpen: 0.91 },
  Depressed: { browLeftY: 0.008, browRightY: 0.008, eyeLeftOpen: 0.85, eyeRightOpen: 0.85 },
  Sulking: { browLeftY: 0.008, browRightY: 0.008, eyeLeftOpen: 0.89, eyeRightOpen: 0.89 },
  Surprised: { browLeftY: -0.026, browRightY: -0.026, eyeLeftOpen: 1.04, eyeRightOpen: 1.04 },
  Embarrassed: { browLeftY: -0.006, browRightY: -0.006, eyeLeftOpen: 0.92, eyeRightOpen: 0.92 },
  Confused: { browLeftY: -0.018, browRightY: 0.005, browLeftTilt: -0.065, eyeLeftOpen: 0.97, eyeRightOpen: 0.91 },
  Curious: { browLeftY: -0.018, browRightY: -0.012, eyeLeftOpen: 1.03, eyeRightOpen: 1.03 },
  Tired: { browLeftY: 0.009, browRightY: 0.009, eyeLeftOpen: 0.84, eyeRightOpen: 0.84 },
};
const POSE_KEYS = Object.keys(NORMAL_POSE) as (keyof ExpressionPose)[];
const EXPRESSION_POSES = Object.fromEntries(
  Object.entries(EXPRESSIONS).map(([name, change]) => [name, { ...NORMAL_POSE, ...change }]),
) as Record<string, ExpressionPose>;

const HAPPY_MOODS = new Set(["Happy", "Gentle", "Proud", "Smug", "Teasing"]);

const MOUTH_SMILE_BY_MOOD: Record<string, number> = {
  Happy: 0.84,
  Gentle: 0.78,
  Proud: 0.72,
  Smug: 0.74,
  Teasing: 0.76,
  Normal: 0.18,
  Curious: 0.12,
  Surprised: -0.05,
  Embarrassed: -0.12,
  Confused: -0.18,
  Tired: -0.20,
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
  Smug: 0.26,
  Teasing: 0.22,
  Surprised: -0.48,
  Curious: -0.22,
  Sulking: -0.30,
  Sad: -0.16,
};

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
    let open = 0.56;
    if (lower === "o" || lower === "u" || ch === "お" || ch === "う" || ch === "哦" || ch === "唔") {
      form = -0.68;
      open = lower === "u" || ch === "う" ? 0.36 : 0.62;
    } else if (lower === "i" || lower === "e" || ch === "い" || ch === "え" || ch === "咦" || ch === "呢") {
      form = 0.66;
      open = lower === "i" || ch === "い" ? 0.34 : 0.54;
    } else if (lower === "a" || ch === "あ" || ch === "啊" || ch === "哈") {
      form = 0.04;
      open = 0.74;
    } else {
      // Deterministic natural vowel cycling across CJK/kana/latin characters
      const bucket = code % 5;
      if (bucket === 0) { open = 0.68; form = 0.02; }       // a
      else if (bucket === 1) { open = 0.38; form = 0.62; }  // i
      else if (bucket === 2) { open = 0.36; form = -0.58; } // u
      else if (bucket === 3) { open = 0.54; form = 0.48; }  // e
      else { open = 0.60; form = -0.52; }                   // o
    }
    const dur = 0.115 + (code % 3) * 0.018;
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
) {
  const tiltRef = useRef({ x: 0, y: 0 });
  const targetTiltRef = useRef({ x: 0, y: 0 });
  const gazeRef = useRef({ x: 0, y: 0 });
  const gazeFixationRef = useRef({ x: 0, y: 0, nextAt: Date.now() / 1000 + 2.0 });
  const moodRef = useRef(mood);
  moodRef.current = mood;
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
    activeMotionRef.current = motionGroup;
    motionStartRef.current = Date.now() / 1000;
    if (motionGroup === "Tap") {
      motionDurationRef.current = 0.82;
    } else if (motionGroup.startsWith("action_")) {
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
    const currentMood = moodRef.current;

    // Smooth mouth amplitude, spectral vowel form & silent text-pace fallback
    const rawShape = mouthSignal.readShape?.();
    const audioMouth = rawShape ? rawShape.open : mouthSignal.read();
    const audioForm = rawShape ? rawShape.form : 0;

    let textMouth = 0;
    let textForm = 0;
    if (audioMouth > 0.02) {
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
          const env = Math.sin(Math.PI * p);
          textMouth = syl.open * env;
          textForm = syl.form;
        } else {
          queue.syllables = [];
          queue.cursor = 0;
          queue.elapsedInSyllable = 0;
        }
      }
    }

    const activeSpeechMouth = Math.max(audioMouth, textMouth);
    const activeSpeechForm = audioMouth > 0.02 ? audioForm : textForm;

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
    let beatMouthOpen = 0;
    let beatMouthForm = 0;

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
          beatMouthOpen = 0.16 * exhale;
          beatMouthForm = -0.45;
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
        : isMouseOverMascotRef.current
          ? tiltRef.current.x / 20
          : beatActive && Math.abs(beatTurnX) > 0.05
            ? clamp(beatTurnX * 1.12, -0.9, 0.9)
            : gazeFixationRef.current.x;
    const gazeTargetY =
      posture === "eyes_closed"
        ? 0.14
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
      if (mg === "Tap") {
        gestureHeadY = -4.2 * envelope;
        gestureBodyY = -1.6 * envelope;
        gestureHeadAngle = 0.052 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureBodyAngle = 0.014 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureArmLeft = -0.058 * envelope;
        gestureArmRight = 0.058 * envelope;
        gestureHappySquint = 0.85 * Math.sin(Math.PI * progress);
      } else if (mg === "Flick" || mg.startsWith("action_shake")) {
        gestureHeadAngle = 0.064 * Math.sin(Math.PI * 3 * progress) * envelope;
        gestureArmLeft = -0.032 * Math.sin(Math.PI * 3 * progress) * envelope;
        gestureArmRight = -0.032 * Math.sin(Math.PI * 3 * progress) * envelope;
      } else if (mg.startsWith("action_nod")) {
        gestureHeadY = 3.6 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureHeadAngle = 0.028 * Math.sin(Math.PI * 2 * progress) * envelope;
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

    // Second-order spring-damper physics for skirt & held props
    const bodyAngVel = (bodyAngleRef.current - prevBodyAngleRef.current) / delta;
    const skirtTarget = -bodyAngleRef.current * 0.55 - bodyAngVel * 0.06 + breeze * 0.85;
    const skirtAcc = (skirtTarget - skirtSpringRef.current.x) * 26 - skirtSpringRef.current.v * 6.2;
    skirtSpringRef.current.v += skirtAcc * delta;
    skirtSpringRef.current.x += skirtSpringRef.current.v * delta;

    const targetObjAngle = clamp(skirtSpringRef.current.x * 0.95 + bodyAngleRef.current * 0.35, -0.045, 0.045);
    objectAngleRef.current += (targetObjAngle - objectAngleRef.current) * (1 - Math.exp(-delta / 0.24));

    // Final blended mouth pose (real audio > text cadence > subtle mood/idle sigh)
    const gestureMouthOpen = motionActive && activeMotionRef.current === "Tap"
      ? 0.24 * Math.sin(Math.PI * clamp(elapsed / Math.max(motionDurationRef.current, 0.01), 0, 1))
      : 0;
    const moodIdleOpen = currentMood === "Surprised" ? 0.28 : 0;
    const targetMouthOpen = clamp(
      Math.max(activeSpeechMouth, beatMouthOpen, gestureMouthOpen, moodIdleOpen),
      0,
      1,
    );
    const mouthBlend = 1 - Math.exp(-delta / (targetMouthOpen > mouthVisualRef.current ? 0.040 : 0.085));
    mouthVisualRef.current += (targetMouthOpen - mouthVisualRef.current) * mouthBlend;

    const moodFormBias = MOUTH_FORM_BIAS_BY_MOOD[currentMood] ?? 0;
    const targetMouthForm = activeSpeechMouth > 0.03
      ? clamp(activeSpeechForm * 0.85 + moodFormBias * 0.30, -1, 1)
      : beatMouthOpen > 0.02
        ? beatMouthForm
        : clamp(moodFormBias, -1, 1);
    mouthFormRef.current += (targetMouthForm - mouthFormRef.current) * (1 - Math.exp(-delta / 0.075));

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
      highFrequency:
        tiltActive
        || gazeActive
        || expressionActive
        || motionActive
        || beatActive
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
