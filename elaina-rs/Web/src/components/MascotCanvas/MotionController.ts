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

// Bounded subtle eyebrow & eye adjustments so authored illustration proportions stay clean.
const EXPRESSIONS: Record<string, Partial<ExpressionPose>> = {
  Happy: { browLeftY: -0.011, browRightY: -0.011, eyeLeftOpen: 0.96, eyeRightOpen: 0.96 },
  Gentle: { browLeftY: -0.007, browRightY: -0.007, eyeLeftOpen: 0.96, eyeRightOpen: 0.96 },
  Proud: { browLeftY: -0.011, browRightY: -0.003, browLeftTilt: -0.045, eyeLeftOpen: 0.95 },
  Smug: { browLeftY: -0.012, browRightY: 0.003, browLeftTilt: -0.055, eyeLeftOpen: 0.92 },
  Teasing: { browLeftY: -0.013, browRightY: 0.003, browLeftTilt: -0.06, eyeLeftOpen: 0.90 },
  Angry: { browLeftY: 0.009, browRightY: 0.009, browLeftTilt: 0.09, browRightTilt: -0.09, eyeLeftOpen: 0.93, eyeRightOpen: 0.93 },
  Annoyed: { browLeftY: 0.007, browRightY: 0.007, browLeftTilt: 0.055, browRightTilt: -0.055, eyeLeftOpen: 0.91, eyeRightOpen: 0.91 },
  Sad: { browLeftY: -0.008, browRightY: -0.008, browLeftTilt: -0.075, browRightTilt: 0.075, eyeLeftOpen: 0.92, eyeRightOpen: 0.92 },
  Depressed: { browLeftY: 0.006, browRightY: 0.006, eyeLeftOpen: 0.86, eyeRightOpen: 0.86 },
  Sulking: { browLeftY: 0.006, browRightY: 0.006, eyeLeftOpen: 0.90, eyeRightOpen: 0.90 },
  Surprised: { browLeftY: -0.020, browRightY: -0.020, eyeLeftOpen: 1.03, eyeRightOpen: 1.03 },
  Embarrassed: { browLeftY: -0.004, browRightY: -0.004, eyeLeftOpen: 0.94, eyeRightOpen: 0.94 },
  Confused: { browLeftY: -0.014, browRightY: 0.004, browLeftTilt: -0.055, eyeLeftOpen: 0.97, eyeRightOpen: 0.92 },
  Curious: { browLeftY: -0.014, browRightY: -0.010, eyeLeftOpen: 1.02, eyeRightOpen: 1.02 },
  Tired: { browLeftY: 0.007, browRightY: 0.007, eyeLeftOpen: 0.85, eyeRightOpen: 0.85 },
};
const POSE_KEYS = Object.keys(NORMAL_POSE) as (keyof ExpressionPose)[];
const EXPRESSION_POSES = Object.fromEntries(
  Object.entries(EXPRESSIONS).map(([name, change]) => [name, { ...NORMAL_POSE, ...change }]),
) as Record<string, ExpressionPose>;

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

export function useMascotMotion(
  mouthSignal: MouthSignal,
  mood: string,
  motionGroup: string,
  ambientPosture: AmbientPosture = "idle_calm",
) {
  const tiltRef = useRef({ x: 0, y: 0 });
  const targetTiltRef = useRef({ x: 0, y: 0 });
  const gazeRef = useRef({ x: 0, y: 0 });
  const gazeFixationRef = useRef({ x: 0, y: 0, nextAt: Date.now() / 1000 + 2.4 });
  const moodRef = useRef(mood);
  moodRef.current = mood;
  const postureRef = useRef<AmbientPosture>(ambientPosture);
  postureRef.current = ambientPosture;
  const expressionRef = useRef<ExpressionPose>({ ...expressionPoseForMood(mood) });
  const lastFrameRef = useRef(Date.now() / 1000);
  const isMouseOverMascotRef = useRef(false);
  const breathProgressRef = useRef(Math.random());
  const mouthVisualRef = useRef(0);

  // Hierarchical kinematics & second-order hair spring state
  const headAngleRef = useRef(0);
  const prevHeadAngleRef = useRef(0);
  const bodyAngleRef = useRef(0);
  const hairSpringRef = useRef({ x: 0, v: 0 });
  const eyeCloseBlendRef = useRef(ambientPosture === "eyes_closed" ? 1 : 0);

  // One-shot interaction motion states
  const motionStartRef = useRef(Date.now() / 1000);
  const motionDurationRef = useRef(0.85);
  const activeMotionRef = useRef("Idle");

  // Natural asymmetric blink (fast close ~65ms, gentle open ~115ms)
  const blinkStartRef = useRef(0);
  const blinkDurationRef = useRef(0.18);
  const blinkNextAtRef = useRef(Date.now() / 1000 + Math.random() * 2.8 + 2.4);

  useEffect(() => {
    const handleMouseMove = (e: MouseEvent) => {
      const maxDist = 360;
      const dx = e.clientX - window.innerWidth / 2;
      const dy = e.clientY - window.innerHeight / 2;
      targetTiltRef.current = {
        x: Math.max(-24, Math.min(24, (dx / maxDist) * 24)),
        y: Math.max(-18, Math.min(18, (dy / maxDist) * 18)),
      };
    };
    window.addEventListener("mousemove", handleMouseMove);
    return () => window.removeEventListener("mousemove", handleMouseMove);
  }, []);

  useEffect(() => {
    activeMotionRef.current = motionGroup;
    motionStartRef.current = Date.now() / 1000;
    if (motionGroup === "Tap") {
      motionDurationRef.current = 0.68;
    } else if (motionGroup.startsWith("action_")) {
      motionDurationRef.current = 1.1;
    } else {
      motionDurationRef.current = 0.85;
    }
  }, [motionGroup]);

  const updateMotion = useCallback(() => {
    const now = Date.now() / 1000;
    const delta = Math.min(0.05, Math.max(0.001, now - lastFrameRef.current));
    lastFrameRef.current = now;

    const posture = postureRef.current;
    const exprBlend = 1 - Math.exp(-delta / 0.22);
    const baseExpression = expressionPoseForMood(moodRef.current);
    const targetExpression: ExpressionPose =
      posture === "late_night_drowsy"
        ? {
            ...baseExpression,
            eyeLeftOpen: Math.min(baseExpression.eyeLeftOpen, 0.86),
            eyeRightOpen: Math.min(baseExpression.eyeRightOpen, 0.86),
          }
        : baseExpression;
    const expression = expressionRef.current;
    let expressionActive = false;
    for (const key of POSE_KEYS) {
      const distance = targetExpression[key] - expression[key];
      if (Math.abs(distance) > 0.002) expressionActive = true;
      expression[key] += distance * exprBlend;
    }

    // Frame-rate-independent smooth cursor follow (subtle, only when hovered)
    const tiltBlend = 1 - Math.exp(-delta / 0.24);
    const targetX = isMouseOverMascotRef.current ? targetTiltRef.current.x : 0;
    const targetY = isMouseOverMascotRef.current ? targetTiltRef.current.y : 0;
    const tiltActive =
      Math.abs(targetX - tiltRef.current.x) > 0.04
      || Math.abs(targetY - tiltRef.current.y) > 0.04;
    tiltRef.current.x += (targetX - tiltRef.current.x) * tiltBlend;
    tiltRef.current.y += (targetY - tiltRef.current.y) * tiltBlend;

    // Natural fixation + micro-saccade gaze (no robotic continuous sine drift)
    if (now >= gazeFixationRef.current.nextAt) {
      const biasX =
        posture === "focused_accompany" ? -0.35
        : posture === "curiously_watching" ? -0.45
        : 0;
      const biasY =
        posture === "late_night_drowsy" ? 0.25
        : posture === "focused_accompany" ? 0.12
        : 0;
      gazeFixationRef.current = {
        x: Math.max(-0.75, Math.min(0.75, biasX + (Math.random() - 0.5) * 0.42)),
        y: Math.max(-0.5, Math.min(0.5, biasY + (Math.random() - 0.5) * 0.28)),
        nextAt: now + 2.0 + Math.random() * 2.6,
      };
    }
    const gazeTargetX =
      posture === "eyes_closed"
        ? 0
        : isMouseOverMascotRef.current
          ? tiltRef.current.x / 24
          : gazeFixationRef.current.x;
    const gazeTargetY =
      posture === "eyes_closed"
        ? 0.12
        : isMouseOverMascotRef.current
          ? tiltRef.current.y / 18
          : gazeFixationRef.current.y;
    const gazeBlend = 1 - Math.exp(-delta / 0.11);
    const gazeActive =
      Math.abs(gazeTargetX - gazeRef.current.x) > 0.015
      || Math.abs(gazeTargetY - gazeRef.current.y) > 0.015;
    gazeRef.current.x += (gazeTargetX - gazeRef.current.x) * gazeBlend;
    gazeRef.current.y += (gazeTargetY - gazeRef.current.y) * gazeBlend;

    // Organic asymmetric breath progression
    const breathPeriod =
      posture === "late_night_drowsy" || posture === "eyes_closed" ? 5.4
      : posture === "focused_accompany" ? 4.5
      : 4.1;
    breathProgressRef.current = (breathProgressRef.current + delta / breathPeriod) % 1;
    const breathExpand = organicBreathWave(breathProgressRef.current); // 0..1
    const breathOffset = (breathExpand - 0.5) * 1.4;

    // Smooth asymmetric blink + smooth eyes_closed blend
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
          // Fast shut (0..0.36), soft open (0.36..1.0)
          if (progress < 0.36) {
            transientBlink = Math.sin((progress / 0.36) * (Math.PI / 2));
          } else {
            const openP = (progress - 0.36) / 0.64;
            transientBlink = Math.cos(openP * (Math.PI / 2));
          }
        } else {
          blinkStartRef.current = 0;
          const doubleBlink = Math.random() < 0.14;
          blinkNextAtRef.current =
            now + (doubleBlink ? 0.18 + Math.random() * 0.1 : 2.8 + Math.random() * 3.2);
        }
      }
    }
    const targetClosed = posture === "eyes_closed" ? 1 : 0;
    const closeBlend = 1 - Math.exp(-delta / 0.14);
    eyeCloseBlendRef.current += (targetClosed - eyeCloseBlendRef.current) * closeBlend;
    const blinkClose = Math.max(transientBlink, eyeCloseBlendRef.current);

    // One-shot interaction gesture (subtle, physically damped)
    const elapsed = now - motionStartRef.current;
    const motionActive = elapsed >= 0 && elapsed < motionDurationRef.current;
    let gestureHeadAngle = 0;
    let gestureHeadY = 0;
    let gestureBodyY = 0;
    if (motionActive) {
      const progress = elapsed / Math.max(motionDurationRef.current, 0.01);
      const envelope = Math.sin(Math.PI * progress) * Math.exp(-progress * 1.1);
      const mg = activeMotionRef.current;
      if (mg === "Tap") {
        gestureHeadY = -2.6 * envelope;
        gestureHeadAngle = 0.022 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureBodyY = -0.9 * envelope;
      } else if (mg === "Flick" || mg.startsWith("action_shake")) {
        gestureHeadAngle = 0.036 * Math.sin(Math.PI * 3 * progress) * envelope;
      } else if (mg.startsWith("action_nod")) {
        gestureHeadY = 2.4 * Math.sin(Math.PI * 2 * progress) * envelope;
      } else if (mg.startsWith("action_wave")) {
        gestureHeadAngle = 0.024 * Math.sin(Math.PI * 2 * progress) * envelope;
        gestureHeadY = -1.2 * envelope;
      } else {
        gestureHeadY = -0.9 * envelope;
      }
    }

    // Continuous posture head & body kinematics (anchored at neck & feet, never detaching)
    let targetHeadAngle = (tiltRef.current.x / 24) * 0.026 + gestureHeadAngle;
    let targetBodyAngle = (tiltRef.current.x / 24) * 0.006;
    let headY = gestureHeadY;
    const bodyY = gestureBodyY;

    if (posture === "music_sway") {
      targetHeadAngle += 0.026 * Math.sin(now * 1.9);
      targetBodyAngle += 0.007 * Math.sin(now * 1.9 - 0.35);
      headY += 0.7 * Math.sin(now * 3.8);
    } else if (posture === "late_night_drowsy") {
      targetHeadAngle += 0.016 * Math.sin(now * 0.55);
      headY += 1.4 + 0.5 * Math.sin(now * 0.6);
    } else if (posture === "curiously_watching") {
      targetHeadAngle += -0.026 + 0.008 * Math.sin(now * 0.85);
    } else if (posture === "focused_accompany") {
      targetHeadAngle += -0.012 + 0.005 * Math.sin(now * 0.45);
    } else {
      targetHeadAngle += 0.011 * Math.sin(now * 0.62) + 0.005 * Math.sin(now * 1.07);
      targetBodyAngle += 0.003 * Math.sin(now * 0.42);
    }

    const headBlend = 1 - Math.exp(-delta / 0.22);
    prevHeadAngleRef.current = headAngleRef.current;
    headAngleRef.current += (targetHeadAngle - headAngleRef.current) * headBlend;
    bodyAngleRef.current += (targetBodyAngle - bodyAngleRef.current) * headBlend;

    // Second-order spring-damper physics for hair secondary motion
    const headAngVel = (headAngleRef.current - prevHeadAngleRef.current) / delta;
    const breeze = 0.0055 * Math.sin(now * 1.15) + 0.0028 * Math.sin(now * 2.05 + 0.9);
    const springTarget = -headAngleRef.current * 0.42 - headAngVel * 0.035 + breeze;
    const stiffness = 38;
    const damping = 8.4;
    const acc = (springTarget - hairSpringRef.current.x) * stiffness - hairSpringRef.current.v * damping;
    hairSpringRef.current.v += acc * delta;
    hairSpringRef.current.x += hairSpringRef.current.v * delta;

    // Smooth mouth amplitude
    const targetMouth = mouthSignal.read();
    const mouthActive = targetMouth > 0.02 || Math.abs(targetMouth - mouthVisualRef.current) > 0.01;
    const mouthBlend = 1 - Math.exp(-delta / (targetMouth > mouthVisualRef.current ? 0.045 : 0.09));
    mouthVisualRef.current += (targetMouth - mouthVisualRef.current) * mouthBlend;

    return {
      tilt: tiltRef.current,
      isMouseOverMascotRef,
      breathOffset,
      breathExpand,
      blinkClose,
      headAngle: headAngleRef.current,
      bodyAngle: bodyAngleRef.current,
      hairSwayFront: hairSpringRef.current.x * 0.65,
      hairSwayBack: hairSpringRef.current.x * 1.15,
      headY,
      bodyY,
      mouthVisual: mouthVisualRef.current,
      gaze: gazeRef.current,
      expression,
      highFrequency:
        tiltActive
        || gazeActive
        || expressionActive
        || motionActive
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
