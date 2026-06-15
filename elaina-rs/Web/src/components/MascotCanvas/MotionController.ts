import { useCallback, useEffect, useRef } from "react";

export function useMascotMotion(mouthOpenVal: number, _mood: string, motionGroup: string) {
  const tiltRef = useRef({ x: 0, y: 0 });
  const targetTiltRef = useRef({ x: 0, y: 0 });
  const isMouseOverMascotRef = useRef(false);
  const breathPhaseRef = useRef(Math.random() * Math.PI * 2);
  const mouthVisualRef = useRef(0);
  // Mirror the prop into a ref so updateMotion can stay referentially
  // stable (it reads only refs). Without this, MascotCanvas's render
  // effect restarts its RAF loop on every parent re-render.
  const mouthOpenValRef = useRef(mouthOpenVal);
  useEffect(() => {
    mouthOpenValRef.current = mouthOpenVal;
  }, [mouthOpenVal]);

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

    const targetX = isMouseOverMascotRef.current ? targetTiltRef.current.x : 0;
    const targetY = isMouseOverMascotRef.current ? targetTiltRef.current.y : 0;
    const tiltActive =
      Math.abs(targetX - tiltRef.current.x) > 0.05
      || Math.abs(targetY - tiltRef.current.y) > 0.05;
    tiltRef.current.x += (targetX - tiltRef.current.x) * 0.12;
    tiltRef.current.y += (targetY - tiltRef.current.y) * 0.12;

    const phase = now * (Math.PI * 2 / 3.8) + breathPhaseRef.current;
    const smoothWave = Math.sin(phase) * 0.82 + Math.sin(phase * 2.0 + 0.8) * 0.18;
    const breathOffset = 1.05 * smoothWave;
    const breathExpand = Math.max(0, smoothWave);

    let blinkScaleY = 1.0;
    if (blinkStartRef.current === 0 && now >= blinkNextAtRef.current) {
      blinkStartRef.current = now;
      blinkDurationRef.current = Math.random() * 0.06 + 0.13;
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

    const targetMouth = mouthOpenValRef.current;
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
      highFrequency: tiltActive || motionActive || blinkStartRef.current > 0 || mouthActive,
    };
  }, []);

  return {
    updateMotion,
    tiltRef,
    isMouseOverMascotRef,
    mouthVisualRef,
  };
}
export type MotionData = ReturnType<typeof useMascotMotion>;
