import React, { useEffect, useRef, useState } from "react";
import type { TheaterCameraCue, TheaterWeatherKind } from "../../Service/theaterApi";

interface BackdropStageProps {
  src: string | null;
  washGradient: string;
  camera?: TheaterCameraCue | null;
  weather?: TheaterWeatherKind;
  theme?: "dark" | "parchment";
}

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  size: number;
  alpha: number;
  phase: number;
}

function createParticle(width: number, height: number, weather: TheaterWeatherKind): Particle {
  const x = Math.random() * width;
  const y = Math.random() * height;
  switch (weather) {
    case "rain":
      return { x, y, vx: -1.8 - Math.random() * 1.2, vy: 12 + Math.random() * 6, size: 12 + Math.random() * 10, alpha: 0.28 + Math.random() * 0.25, phase: 0 };
    case "snow":
      return { x, y, vx: (Math.random() - 0.5) * 0.7, vy: 0.9 + Math.random() * 1.1, size: 1.8 + Math.random() * 2.5, alpha: 0.45 + Math.random() * 0.35, phase: Math.random() * Math.PI * 2 };
    case "embers":
      return { x, y, vx: (Math.random() - 0.5) * 0.5, vy: -0.9 - Math.random() * 1.1, size: 1.5 + Math.random() * 2.2, alpha: 0.45 + Math.random() * 0.45, phase: Math.random() * Math.PI * 2 };
    case "sakura":
      return { x, y, vx: 0.6 + Math.random() * 0.8, vy: 0.8 + Math.random() * 0.8, size: 4 + Math.random() * 3, alpha: 0.5 + Math.random() * 0.35, phase: Math.random() * Math.PI * 2 };
    case "dust":
    default:
      return { x, y, vx: (Math.random() - 0.5) * 0.25, vy: -0.18 - Math.random() * 0.22, size: 1.2 + Math.random() * 1.8, alpha: 0.22 + Math.random() * 0.32, phase: Math.random() * Math.PI * 2 };
  }
}

const BackdropStage = React.memo(function BackdropStage({
  src,
  washGradient,
  camera,
  weather = "none",
  theme = "dark",
}: BackdropStageProps) {
  const [displayedSrc, setDisplayedSrc] = useState<string | null>(src);
  const [fadingPrevSrc, setFadingPrevSrc] = useState<string | null>(null);
  const [fadeInActive, setFadeInActive] = useState(true);
  const displayedSrcRef = useRef<string | null>(src);
  const fadeRafRef = useRef<number | null>(null);
  const clearPrevTimerRef = useRef<number | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const clearTransitionTimers = () => {
      if (fadeRafRef.current !== null) {
        cancelAnimationFrame(fadeRafRef.current);
        fadeRafRef.current = null;
      }
      if (clearPrevTimerRef.current !== null) {
        window.clearTimeout(clearPrevTimerRef.current);
        clearPrevTimerRef.current = null;
      }
    };

    if (!src) {
      clearTransitionTimers();
      displayedSrcRef.current = null;
      setDisplayedSrc(null);
      setFadingPrevSrc(null);
      setFadeInActive(true);
      return;
    }
    if (src === displayedSrcRef.current) return;
    let cancelled = false;
    const preload = new Image();
    preload.src = src;
    preload
      .decode()
      .catch(() => {})
      .finally(() => {
        if (cancelled) return;
        clearTransitionTimers();
        const prevSrc = displayedSrcRef.current;
        displayedSrcRef.current = src;
        setFadingPrevSrc(prevSrc);
        setDisplayedSrc(src);
        setFadeInActive(false);
        fadeRafRef.current = requestAnimationFrame(() => {
          fadeRafRef.current = requestAnimationFrame(() => {
            fadeRafRef.current = null;
            if (!cancelled) setFadeInActive(true);
          });
        });
        clearPrevTimerRef.current = window.setTimeout(() => {
          clearPrevTimerRef.current = null;
          if (!cancelled) setFadingPrevSrc(null);
        }, 1250);
      });
    return () => {
      cancelled = true;
      clearTransitionTimers();
    };
  }, [src]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || weather === "none") return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const particleCount = weather === "rain" ? 42 : weather === "dust" ? 20 : weather === "snow" ? 32 : 24;
    let particles: Particle[] = [];
    let rafId = 0;
    let cachedW = 1280;
    let cachedH = 720;

    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      const dpr = 1;
      cachedW = Math.max(1, Math.floor(rect.width * dpr));
      cachedH = Math.max(1, Math.floor(rect.height * dpr));
      canvas.width = cachedW;
      canvas.height = cachedH;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      particles = Array.from({ length: particleCount }, () =>
        createParticle(cachedW, cachedH, weather),
      );
    };

    resize();
    window.addEventListener("resize", resize);

    let tick = 0;
    let lastFrameTime = 0;
    let disposed = false;
    const step = (frameTime: number) => {
      rafId = 0;
      if (disposed || document.hidden) {
        lastFrameTime = 0;
        return;
      }
      if (lastFrameTime > 0 && frameTime - lastFrameTime < 31) {
        rafId = requestAnimationFrame(step);
        return;
      }
      const rawDtMs = lastFrameTime > 0 ? frameTime - lastFrameTime : 33.33;
      lastFrameTime = frameTime;
      const dtScale = Math.min(2.5, Math.max(0.2, rawDtMs / 16.67));
      tick += 0.022 * dtScale;
      const w = cachedW;
      const h = cachedH;
      ctx.clearRect(0, 0, w, h);

      for (const p of particles) {
        p.x += (p.vx + (weather === "snow" || weather === "sakura" ? Math.sin(tick + p.phase) * 0.45 : 0)) * dtScale * 0.55;
        p.y += p.vy * dtScale * 0.55;
        if (p.y > h + 20) {
          p.y = -12;
          p.x = Math.random() * w;
        } else if (p.y < -20) {
          p.y = h + 12;
          p.x = Math.random() * w;
        }
        if (p.x > w + 20) p.x = -12;
        if (p.x < -20) p.x = w + 12;

        if (weather === "rain") {
          ctx.strokeStyle =
            theme === "parchment"
              ? `rgba(82, 108, 152, ${p.alpha * 0.62})`
              : `rgba(196, 214, 240, ${p.alpha * 0.78})`;
          ctx.lineWidth = 1.1;
          ctx.beginPath();
          ctx.moveTo(p.x, p.y);
          ctx.lineTo(p.x + p.vx * 1.4, p.y + p.size);
          ctx.stroke();
        } else if (weather === "snow") {
          ctx.fillStyle =
            theme === "parchment"
              ? `rgba(255, 253, 248, ${Math.min(0.92, p.alpha + 0.18)})`
              : `rgba(245, 240, 232, ${p.alpha})`;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
          ctx.fill();
        } else if (weather === "embers") {
          ctx.fillStyle =
            theme === "parchment"
              ? `rgba(186, 128, 56, ${p.alpha * 0.78})`
              : `rgba(223, 168, 86, ${p.alpha})`;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.size * 0.92, 0, Math.PI * 2);
          ctx.fill();
        } else if (weather === "sakura") {
          ctx.save();
          ctx.translate(p.x, p.y);
          ctx.rotate(tick * 1.5 + p.phase);
          ctx.fillStyle =
            theme === "parchment"
              ? `rgba(188, 118, 144, ${p.alpha * 0.65})`
              : `rgba(235, 200, 226, ${p.alpha * 0.85})`;
          ctx.beginPath();
          ctx.ellipse(0, 0, p.size, p.size * 0.52, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        } else {
          ctx.fillStyle =
            theme === "parchment"
              ? `rgba(176, 138, 72, ${p.alpha * 0.72})`
              : `rgba(223, 192, 134, ${p.alpha * 0.85})`;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      rafId = requestAnimationFrame(step);
    };

    const scheduleIfVisible = () => {
      if (!disposed && !document.hidden && rafId === 0) {
        lastFrameTime = 0;
        rafId = requestAnimationFrame(step);
      }
    };
    const handleVisibility = () => {
      if (document.hidden) {
        if (rafId !== 0) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
        lastFrameTime = 0;
      } else {
        scheduleIfVisible();
      }
    };
    document.addEventListener("visibilitychange", handleVisibility);
    scheduleIfVisible();

    return () => {
      disposed = true;
      if (rafId !== 0) cancelAnimationFrame(rafId);
      document.removeEventListener("visibilitychange", handleVisibility);
      window.removeEventListener("resize", resize);
    };
  }, [weather, theme]);

  const bgParallax =
    camera === "close_up"
      ? "scale-[1.04] blur-[2px]"
      : camera === "wide"
        ? "scale-100 blur-0"
        : "scale-[1.015] blur-0";

  return (
    <div className="absolute inset-0 overflow-hidden pointer-events-none">
      <div
        className="absolute inset-0 transition-all duration-1000"
        style={{ background: washGradient }}
      />
      {fadingPrevSrc && (
        <img
          src={fadingPrevSrc}
          alt=""
          className={`absolute inset-0 w-full h-full object-cover transition-transform duration-700 ${bgParallax}`}
        />
      )}
      {displayedSrc && (
        <img
          src={displayedSrc}
          alt="Scene Backdrop"
          className={`absolute inset-0 w-full h-full object-cover transition-all duration-[1200ms] ease-out ${bgParallax} ${
            fadeInActive ? "opacity-100" : "opacity-0"
          }`}
        />
      )}
      {!displayedSrc && (
        <div
          className="absolute inset-0"
          style={{
            background:
              theme === "parchment"
                ? "radial-gradient(ellipse at 50% 42%, rgba(255, 253, 248, 0.72) 0%, rgba(235, 221, 196, 0.36) 56%, rgba(198, 174, 136, 0.28) 100%)"
                : "radial-gradient(ellipse at 50% 44%, rgba(223, 192, 134, 0.10) 0%, rgba(142, 82, 107, 0.08) 38%, rgba(14, 11, 18, 0.52) 100%)",
          }}
        />
      )}
      <div
        className="absolute inset-0"
        style={{
          background:
            theme === "parchment"
              ? displayedSrc
                ? "linear-gradient(180deg, rgba(247,241,229,0.22) 0%, rgba(247,241,229,0.0) 24%, rgba(247,241,229,0.06) 72%, rgba(245,237,222,0.84) 100%)"
                : "linear-gradient(180deg, rgba(249,244,232,0.16) 0%, transparent 32%, transparent 76%, rgba(242,233,216,0.78) 100%)"
              : "linear-gradient(180deg, rgba(18,14,22,0.74) 0%, rgba(22,18,28,0.10) 34%, rgba(20,16,26,0.22) 60%, rgba(16,13,20,0.94) 100%)",
        }}
      />
      {weather !== "none" && (
        <canvas
          ref={canvasRef}
          className="absolute inset-0 w-full h-full pointer-events-none"
        />
      )}
    </div>
  );
});

export default BackdropStage;
