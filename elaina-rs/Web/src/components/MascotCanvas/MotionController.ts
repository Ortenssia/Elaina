import { useCallback, useEffect, useRef } from "react";
import type { MouthSignal } from "../../Service/mouthSignal";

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

const EXPRESSIONS: Record<string, Partial<ExpressionPose>> = {
  Happy: { browLeftY: -0.014, browRightY: -0.014, eyeLeftOpen: 0.94, eyeRightOpen: 0.94 },
  Gentle: { browLeftY: -0.008, browRightY: -0.008, eyeLeftOpen: 0.95, eyeRightOpen: 0.95 },
  Proud: { browLeftY: -0.013, browRightY: -0.004, browLeftTilt: -0.06, eyeLeftOpen: 0.92 },
  Smug: { browLeftY: -0.015, browRightY: 0.003, browLeftTilt: -0.08, eyeLeftOpen: 0.88 },
  Teasing: { browLeftY: -0.017, browRightY: 0.004, browLeftTilt: -0.09, eyeLeftOpen: 0.83 },
  Angry: { browLeftY: 0.012, browRightY: 0.012, browLeftTilt: 0.12, browRightTilt: -0.12, eyeLeftOpen: 0.88, eyeRightOpen: 0.88 },
  Annoyed: { browLeftY: 0.008, browRightY: 0.008, browLeftTilt: 0.07, browRightTilt: -0.07, eyeLeftOpen: 0.86, eyeRightOpen: 0.86 },
  Sad: { browLeftY: -0.009, browRightY: -0.009, browLeftTilt: -0.09, browRightTilt: 0.09, eyeLeftOpen: 0.88, eyeRightOpen: 0.88 },
  Depressed: { browLeftY: 0.008, browRightY: 0.008, eyeLeftOpen: 0.77, eyeRightOpen: 0.77 },
  Sulking: { browLeftY: 0.007, browRightY: 0.007, eyeLeftOpen: 0.85, eyeRightOpen: 0.85 },
  Surprised: { browLeftY: -0.027, browRightY: -0.027, eyeLeftOpen: 1.08, eyeRightOpen: 1.08 },
  Embarrassed: { browLeftY: -0.005, browRightY: -0.005, eyeLeftOpen: 0.91, eyeRightOpen: 0.91 },
  Confused: { browLeftY: -0.018, browRightY: 0.005, browLeftTilt: -0.07, eyeLeftOpen: 0.95, eyeRightOpen: 0.87 },
  Curious: { browLeftY: -0.018, browRightY: -0.014, eyeLeftOpen: 1.04, eyeRightOpen: 1.04 },
  Tired: { browLeftY: 0.009, browRightY: 0.009, eyeLeftOpen: 0.72, eyeRightOpen: 0.72 },
};
const POSE_KEYS = Object.keys(NORMAL_POSE) as (keyof ExpressionPose)[];
const EXPRESSION_POSES = Object.fromEntries(
  Object.entries(EXPRESSIONS).map(([name, change]) => [name, { ...NORMAL_POSE, ...change }]),
) as Record<string, ExpressionPose>;

export function expressionPoseForMood(mood: string): ExpressionPose {
  return EXPRESSION_POSES[mood] ?? NORMAL_POSE;
}

export function useMascotMotion(
  mouthSignal: MouthSignal,
  mood: string,
  motionGroup: string,
  ambientPosture: AmbientPosture = "idle_calm",
) {
  const tiltRef = useRef({ x: 0, y: 0 });
  const targetTiltRef = useRef({ x: 0, y: 0 });
  const gazeRef = useRef({ x: 0, y: 0 });
  const moodRef = useRef(mood);
  moodRef.current = mood;
  const postureRef = useRef<AmbientPosture>(ambientPosture);
  postureRef.current = ambientPosture;
  const expressionRef = useRef<ExpressionPose>({ ...expressionPoseForMood(mood) });
  const lastFrameRef = useRef(Date.now() / 1000);
  const isMouseOverMascotRef = useRef(false);
  const breathPhaseRef = useRef(Math.random() * Math.PI * 2);
  const mouthVisualRef = useRef(0);

  // Motion states
  const motionStartRef = useRef(Date.now() / 1000);
  const motionDurationRef = useRef(0.9);
  const activeMotionRef = useRef("Idle");

  // Blinking states
  const blinkStartRef = useRef(0);
  const blinkDurationRef = useRef(0.16);
  const blinkNextAtRef = useRef(Date.now() / 1000 + Math.random() * 2.6 + 2.2);

  // Track mouse movement for look-at effect (tilt)
  useEffect(() => {
    const handleMouseMove = (e: MouseEvent) => {
      const maxDist = 300;
      const width = window.innerWidth;
      const height = window.innerHeight;
      const centerX = width / 2;
      const centerY = height / 2;
      const dx = e.clientX - centerX;
      const dy = e.clientY - centerY;

      targetTiltRef.current = {
        x: Math.max(-30, Math.min(30, (dx / maxDist) * 30)),
        y: Math.max(-30, Math.min(30, (dy / maxDist) * 30)),
      };
    };

    window.addEventListener("mousemove", handleMouseMove);
    return () => window.removeEventListener("mousemove", handleMouseMove);
  }, []);

  // Trigger motion when it changes
  useEffect(() => {
    activeMotionRef.current = motionGroup;
    motionStartRef.current = Date.now() / 1000;
    if (motionGroup === "Tap") {
      motionDurationRef.current = 0.72;
    } else if (motionGroup.startsWith("action_")) {
      motionDurationRef.current = 1.2;
    } else {
      motionDurationRef.current = 0.95;
    }
  }, [motionGroup]);

  const updateMotion = useCallback(() => {
    const now = Date.now() / 1000;
    const delta = Math.min(0.05, Math.max(0, now - lastFrameRef.current));
    lastFrameRef.current = now;
    const blend = 1 - Math.exp(-delta / 0.16);
    const posture = postureRef.current;
    const baseExpression = expressionPoseForMood(moodRef.current);
    const targetExpression: ExpressionPose =
      posture === "eyes_closed"
        ? { ...baseExpression, eyeLeftOpen: 0.14, eyeRightOpen: 0.14 }
        : posture === "late_night_drowsy"
          ? { ...baseExpression, eyeLeftOpen: Math.min(baseExpression.eyeLeftOpen, 0.72), eyeRightOpen: Math.min(baseExpression.eyeRightOpen, 0.72) }
          : baseExpression;
    const expression = expressionRef.current;
    let expressionActive = false;
    for (const key of POSE_KEYS) {
      const distance = targetExpression[key] - expression[key];
      if (Math.abs(distance) > 0.003) expressionActive = true;
      expression[key] += distance * blend;
    }

    const targetX = isMouseOverMascotRef.current ? targetTiltRef.current.x : 0;
    const targetY = isMouseOverMascotRef.current ? targetTiltRef.current.y : 0;
    const tiltActive =
      Math.abs(targetX - tiltRef.current.x) > 0.05
      || Math.abs(targetY - tiltRef.current.y) > 0.05;
    tiltRef.current.x += (targetX - tiltRef.current.x) * 0.12;
    tiltRef.current.y += (targetY - tiltRef.current.y) * 0.12;
    const idleGazeX =
      posture === "focused_accompany" ? -0.18 + 0.04 * Math.sin(now * 0.4)
      : posture === "curiously_watching" ? -0.24 + 0.08 * Math.sin(now * 0.9)
      : posture === "eyes_closed" ? 0
      : 0.16 * Math.sin(now * 0.73);
    const idleGazeY =
      posture === "late_night_drowsy" ? 0.16 + 0.04 * Math.sin(now * 0.35)
      : posture === "focused_accompany" ? 0.08
      : posture === "eyes_closed" ? 0.1
      : 0.10 * Math.sin(now * 0.51 + 1.2);
    const gazeTargetX = isMouseOverMascotRef.current ? targetTiltRef.current.x / 30 : idleGazeX;
    const gazeTargetY = isMouseOverMascotRef.current ? targetTiltRef.current.y / 30 : idleGazeY;
    const gazeActive = Math.abs(gazeTargetX - gazeRef.current.x) > 0.02 || Math.abs(gazeTargetY - gazeRef.current.y) > 0.02;
    gazeRef.current.x += (gazeTargetX - gazeRef.current.x) * blend;
    gazeRef.current.y += (gazeTargetY - gazeRef.current.y) * blend;

    const breathPeriod =
      posture === "late_night_drowsy" || posture === "eyes_closed" ? 5.2
      : posture === "focused_accompany" ? 4.4
      : 3.8;
    const phase = now * (Math.PI * 2 / breathPeriod) + breathPhaseRef.current;
    const smoothWave = Math.sin(phase) * 0.82 + Math.sin(phase * 2.0 + 0.8) * 0.18;
    const breathAmp = posture === "focused_accompany" ? 0.82 : 1.05;
    const breathOffset = breathAmp * smoothWave;
    const breathExpand = Math.max(0, smoothWave);

    let blinkScaleY = posture === "eyes_closed" ? 0.14 : 1.0;
    if (posture !== "eyes_closed") {
      if (blinkStartRef.current === 0 && now >= blinkNextAtRef.current) {
        blinkStartRef.current = now;
        const baseDur = posture === "late_night_drowsy" ? 0.24 : 0.13;
        blinkDurationRef.current = Math.random() * 0.06 + baseDur;
      }
      if (blinkStartRef.current > 0) {
        const progress = (now - blinkStartRef.current) / Math.max(blinkDurationRef.current, 0.01);
        if (progress < 1.0) {
          const closed = Math.pow(Math.sin(Math.PI * progress), 0.72);
          blinkScaleY = Math.max(0.14, 1.0 - 0.90 * closed);
        } else {
          blinkStartRef.current = 0;
          const doubleBlink = Math.random() < 0.18;
          blinkNextAtRef.current = now + (doubleBlink ? Math.random() * 0.12 + 0.16 : Math.random() * 3.4 + 2.4);
        }
      }
    }

    const elapsed = now - motionStartRef.current;
    const motionActive = elapsed >= 0 && elapsed < motionDurationRef.current;
    let headX = 0;
    let headY = 0;
    let bodyY = 0;
    if (motionActive) {
      const progress = elapsed / Math.max(motionDurationRef.current, 0.01);
      const pulse = Math.sin(Math.PI * progress) * (1.0 - 0.18 * progress);
      const mg = activeMotionRef.current;

      if (mg === "Tap") {
        headY = -4.5 * pulse;
        bodyY = -1.8 * pulse;
      } else if (mg === "Flick") {
        const sway = Math.sin(Math.PI * 2 * progress * 1.15);
        headX = 4.2 * sway * pulse;
        headY = -1.3 * pulse;
      } else if (mg.startsWith("action_wave")) {
        const wave = Math.sin(Math.PI * 3 * progress);
        headX = 3.0 * wave * pulse;
        headY = -1.0 * pulse;
      } else if (mg.startsWith("action_nod")) {
        headY = -3.5 * (1 - Math.abs(progress * 2 - 1)) * 2;
      } else if (mg.startsWith("action_shake")) {
        const shake = Math.sin(Math.PI * 6 * progress);
        headX = 2.5 * shake * pulse;
      } else if (mg.startsWith("action_") || mg.startsWith("expr_")) {
        headY = -2.0 * pulse;
        bodyY = -0.6 * pulse;
      } else if (mg === "Idle" || mg.startsWith("mood_")) {
        headY = -1.2 * pulse;
        bodyY = -0.4 * pulse;
      } else {
        headY = -1.2 * pulse;
        bodyY = -0.4 * pulse;
      }
    }
    if (posture === "music_sway") {
      headX += 1.65 * Math.sin(now * 2.1 + breathPhaseRef.current);
      headY += 0.65 * Math.cos(now * 4.2 + breathPhaseRef.current);
      bodyY += 0.55 * Math.sin(now * 2.1 + breathPhaseRef.current);
    } else if (posture === "late_night_drowsy") {
      headX += 0.28 * Math.sin(now * 0.55 + breathPhaseRef.current);
      headY += 1.1 + 0.45 * Math.sin(now * 0.72 + breathPhaseRef.current);
    } else if (posture === "curiously_watching") {
      headX += -0.9 + 0.4 * Math.sin(now * 0.9 + breathPhaseRef.current);
      headY += -0.45 + 0.3 * Math.sin(now * 1.1 + breathPhaseRef.current);
    } else {
      headX += 0.45 * Math.sin(now * 0.83 + breathPhaseRef.current);
      headY += 0.35 * Math.sin(now * 1.17 + breathPhaseRef.current);
    }

    const targetMouth = mouthSignal.read();
    const mouthActive = targetMouth > 0.02 || Math.abs(targetMouth - mouthVisualRef.current) > 0.01;
    mouthVisualRef.current += (targetMouth - mouthVisualRef.current) * (targetMouth > mouthVisualRef.current ? 0.50 : 0.24);

    return {
      tilt: tiltRef.current,
      isMouseOverMascotRef,
      breathOffset,
      breathExpand,
      blinkScaleY,
      headX,
      headY,
      bodyY,
      mouthVisual: mouthVisualRef.current,
      gaze: gazeRef.current,
      expression,
      highFrequency: tiltActive || gazeActive || expressionActive || motionActive || blinkStartRef.current > 0 || mouthActive,
    };
  }, [mouthSignal]);

  return {
    updateMotion,
    tiltRef,
    isMouseOverMascotRef,
    mouthVisualRef,
  };
}
