import { useEffect, useRef, useState } from "react";
import type { TheaterCameraCue, TheaterWeatherKind } from "../../Service/theaterApi";

interface BackdropStageProps {
  src: string | null;
  washGradient: string;
  camera?: TheaterCameraCue | null;
  weather?: TheaterWeatherKind;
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

export default function BackdropStage({
  src,
  washGradient,
  camera,
  weather = "none",
}: BackdropStageProps) {
  const [displayedSrc, setDisplayedSrc] = useState<string | null>(src);
  const [fadingPrevSrc, setFadingPrevSrc] = useState<string | null>(null);
  const [fadeInActive, setFadeInActive] = useState(true);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    if (!src) {
      setDisplayedSrc(null);
      setFadingPrevSrc(null);
      return;
    }
    if (src === displayedSrc) return;
    let cancelled = false;
    const preload = new Image();
    preload.src = src;
    preload
      .decode()
      .catch(() => {})
      .finally(() => {
        if (cancelled) return;
        setFadingPrevSrc(displayedSrc);
        setDisplayedSrc(src);
        setFadeInActive(false);
        requestAnimationFrame(() => {
          if (!cancelled) setFadeInActive(true);
        });
        window.setTimeout(() => {
          if (!cancelled) setFadingPrevSrc(null);
        }, 1250);
      });
    return () => {
      cancelled = true;
    };
  }, [src, displayedSrc]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || weather === "none") return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const particleCount = weather === "rain" ? 42 : weather === "dust" ? 20 : weather === "snow" ? 32 : 24;
    let particles: Particle[] = [];
    let rafId = 0;

    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      const dpr = 1;
      canvas.width = Math.max(1, Math.floor(rect.width * dpr));
      canvas.height = Math.max(1, Math.floor(rect.height * dpr));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      particles = Array.from({ length: particleCount }, () =>
        createParticle(Math.max(1, rect.width), Math.max(1, rect.height), weather),
      );
    };

    resize();
    window.addEventListener("resize", resize);

    let tick = 0;
    let lastFrameTime = 0;
    const step = (frameTime: number) => {
      if (document.hidden || frameTime - lastFrameTime < 32) {
        rafId = requestAnimationFrame(step);
        return;
      }
      lastFrameTime = frameTime;
      tick += 0.045;
      const w = canvas.clientWidth || 1280;
      const h = canvas.clientHeight || 720;
      ctx.clearRect(0, 0, w, h);

      for (const p of particles) {
        p.x += p.vx + (weather === "snow" || weather === "sakura" ? Math.sin(tick + p.phase) * 0.45 : 0);
        p.y += p.vy;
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
          ctx.strokeStyle = `rgba(196, 214, 240, ${p.alpha * 0.78})`;
          ctx.lineWidth = 1.1;
          ctx.beginPath();
          ctx.moveTo(p.x, p.y);
          ctx.lineTo(p.x + p.vx * 1.4, p.y + p.size);
          ctx.stroke();
        } else if (weather === "snow") {
          ctx.fillStyle = `rgba(245, 240, 232, ${p.alpha})`;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
          ctx.fill();
        } else if (weather === "embers") {
          ctx.fillStyle = `rgba(223, 168, 86, ${p.alpha})`;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.size * 0.92, 0, Math.PI * 2);
          ctx.fill();
        } else if (weather === "sakura") {
          ctx.save();
          ctx.translate(p.x, p.y);
          ctx.rotate(tick * 1.5 + p.phase);
          ctx.fillStyle = `rgba(235, 200, 226, ${p.alpha * 0.85})`;
          ctx.beginPath();
          ctx.ellipse(0, 0, p.size, p.size * 0.52, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        } else {
          ctx.fillStyle = `rgba(223, 192, 134, ${p.alpha * 0.85})`;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      rafId = requestAnimationFrame(step);
    };
    rafId = requestAnimationFrame(step);

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("resize", resize);
    };
  }, [weather]);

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
              "radial-gradient(ellipse at 50% 44%, rgba(223, 192, 134, 0.10) 0%, rgba(142, 82, 107, 0.08) 38%, rgba(14, 11, 18, 0.52) 100%)",
          }}
        />
      )}
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(180deg, rgba(18,14,22,0.74) 0%, rgba(22,18,28,0.10) 34%, rgba(20,16,26,0.22) 60%, rgba(16,13,20,0.94) 100%)",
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
}
