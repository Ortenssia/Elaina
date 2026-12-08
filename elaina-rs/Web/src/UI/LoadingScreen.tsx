import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { commandBus } from "../Service/commandBus";
import { LoadingStyles } from "./Loading/LoadingAnimation";
import { warmupOpeningPool, getRandomOpening, type Opening } from "../Service/openingGenerator";
import WindowControls from "./WindowControls";
import { LoadingSteps } from "./Loading/LoadingSteps";
import {
  elainaLineartFace,
  elainaLineartRobed,
  elainaPropHat,
  elainaPropBroom,
  elainaPropWand,
} from "../assets/grimoireAssets";

export interface LoadingStep {
  id: string;
  label: string;
  sublabel?: string;
  status: "pending" | "loading" | "done" | "error";
  background?: boolean;
}

export interface LoadingScreenModel {
  steps: LoadingStep[];
  visible: boolean;
  launchMode?: "prod" | "dev";
  opening?: Opening;
}

export interface LoadingScreenActions {
  onQuit?: () => void;
  onAnimationEnd?: (opening: Opening) => void;
}

interface Props {
  actions?: LoadingScreenActions;
  model: LoadingScreenModel;
}

const JOURNEY_STAGES = ["启程", "记忆", "声带", "视界", "降临"] as const;

export default function LoadingScreen({ actions, model }: Props) {
  const { steps, visible, launchMode = "prod" } = model;
  const {
    onAnimationEnd,
    onQuit = () => {
      void commandBus.quitApp().catch(() => getCurrentWindow().close());
    },
  } = actions ?? {};

  const [fadingOut, setFadingOut] = useState(false);
  const [hidden, setHidden] = useState(false);
  const [fallbackOpening] = useState(() => {
    warmupOpeningPool(30);
    return getRandomOpening();
  });
  const opening = model.opening ?? fallbackOpening;
  const openingLine = opening.zh;
  const [displayedText, setDisplayedText] = useState("");
  const [textDone, setTextDone] = useState(false);
  const typingRef = useRef<number | null>(null);
  const completionRef = useRef(false);
  const finishTimerRef = useRef<number | null>(null);
  const onAnimationEndRef = useRef(onAnimationEnd);
  onAnimationEndRef.current = onAnimationEnd;
  const prevVisible = useRef(visible);

  const [devLogs, setDevLogs] = useState<string[]>([]);

  const getPoeticProgressText = () => {
    const total = steps.length;
    const done = steps.filter((s) => s.status === "done").length;
    const progressVal = total > 0 ? done / total : 0;
    if (progressVal < 0.25) return "旅行开始，正在翻开冒险日志……";
    if (progressVal < 0.5) return "整理行囊，调配备用魔法药剂……";
    if (progressVal < 0.85) return "感知周围的以太流，唤醒魔法声带……";
    return "灰之魔女伊蕾娜，即将启程……";
  };

  useEffect(() => {
    if (launchMode === "dev" && visible) {
      const logs: string[] = [];
      steps.forEach((s) => {
        if (s.status === "loading") {
          logs.push(`[${new Date().toLocaleTimeString()}] [BOOTING] ${s.id} - ${s.label}...`);
        } else if (s.status === "done") {
          logs.push(`[${new Date().toLocaleTimeString()}] [READY] ${s.id} -> ${s.sublabel || "active"}`);
        } else if (s.status === "error") {
          logs.push(`[${new Date().toLocaleTimeString()}] [FAIL] ${s.id} -> ${s.sublabel || "failed"}`);
        }
      });
      setDevLogs((prev) => {
        const merged = [...prev];
        logs.forEach((line) => {
          if (!merged.includes(line)) {
            merged.push(line);
          }
        });
        return merged;
      });
    }
  }, [steps, launchMode, visible]);

  const finishLoading = useCallback(
    (fadeMs: number) => {
      if (completionRef.current) return;
      completionRef.current = true;
      setFadingOut(true);
      finishTimerRef.current = window.setTimeout(() => {
        finishTimerRef.current = null;
        setHidden(true);
        onAnimationEndRef.current?.(opening);
      }, fadeMs);
    },
    [opening],
  );

  useEffect(
    () => () => {
      if (finishTimerRef.current !== null) window.clearTimeout(finishTimerRef.current);
    },
    [],
  );

  const handleSkipLoading = () => finishLoading(450);

  useEffect(() => {
    if (!visible) return;
    if (launchMode === "dev") {
      setTextDone(true);
      return;
    }
    let i = 0;
    setDisplayedText("");
    setTextDone(false);

    const type = () => {
      if (i < openingLine.length) {
        i++;
        setDisplayedText(openingLine.slice(0, i));
        const delay = openingLine[i - 1] === "。" || openingLine[i - 1] === "——" ? 320 : 42;
        typingRef.current = window.setTimeout(type, delay);
      } else {
        setTextDone(true);
      }
    };
    typingRef.current = window.setTimeout(type, 600);
    return () => {
      if (typingRef.current) clearTimeout(typingRef.current);
    };
  }, [visible, openingLine, launchMode]);

  const allDone =
    steps.length > 0 && steps.every((s) => s.background || s.status === "done" || s.status === "error");
  useEffect(() => {
    if (!visible) return;
    if (allDone && textDone) {
      const timer = window.setTimeout(() => {
        finishLoading(700);
      }, 800);
      return () => clearTimeout(timer);
    }
  }, [allDone, textDone, visible, finishLoading]);

  useEffect(() => {
    if (!visible && prevVisible.current) {
      setFadingOut(false);
      setHidden(false);
    }
    prevVisible.current = visible;
  }, [visible]);

  if (!visible || hidden) return null;

  const totalSteps = steps.length;
  const doneCount = steps.filter((s) => s.status === "done").length;
  const progress = totalSteps > 0 ? doneCount / totalSteps : 0;
  const currentStep = steps.find((step) => step.status === "loading" || step.status === "pending");
  const failedStep = steps.find((step) => step.status === "error");
  const completedStages = Math.min(
    JOURNEY_STAGES.length,
    Math.max(1, Math.round(progress * JOURNEY_STAGES.length)),
  );

  return (
    <>
      <LoadingStyles />

      <div
        className="parchment-page"
        style={{
          position: "fixed",
          overflow: "hidden",
          inset: 0,
          zIndex: 20000,
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          justifyContent: "flex-start",
          color: "#2F2722",
          transition: "opacity 0.7s ease",
          opacity: fadingOut ? 0 : 1,
          pointerEvents: fadingOut ? "none" : "auto",
          cursor: "move",
          border: "1px solid rgba(182, 154, 108, 0.44)",
        }}
        data-tauri-drag-region
        onMouseDown={(e) => {
          if (e.button !== 0) return;
          const target = e.target as HTMLElement | null;
          if (target?.closest("button, input, textarea, select, a")) return;
          e.preventDefault();
          e.stopPropagation();
          const appWindow = getCurrentWindow();
          void appWindow.startDragging().catch((err) => console.debug("Window drag ignored:", err));
        }}
      >
        {/* Single refined antique-brass inner frame & light corner ticks */}
        <div
          aria-hidden="true"
          style={{
            position: "absolute",
            inset: 10,
            borderRadius: 12,
            border: "1px solid rgba(197, 162, 101, 0.34)",
            pointerEvents: "none",
            zIndex: 1,
          }}
        />
        <svg
          aria-hidden="true"
          viewBox="0 0 28 28"
          fill="none"
          style={{ position: "absolute", top: 15, left: 15, width: 22, height: 22, opacity: 0.56, pointerEvents: "none", zIndex: 1 }}
        >
          <path d="M2 16 V4 C2 2.9 2.9 2 4 2 H16" stroke="#B08A4E" strokeWidth="1.2" />
          <circle cx="5.5" cy="5.5" r="1.1" fill="#38487E" />
        </svg>
        <svg
          aria-hidden="true"
          viewBox="0 0 28 28"
          fill="none"
          style={{ position: "absolute", bottom: 15, left: 15, width: 22, height: 22, opacity: 0.56, pointerEvents: "none", zIndex: 1 }}
        >
          <path d="M2 12 V24 C2 25.1 2.9 26 4 26 H16" stroke="#B08A4E" strokeWidth="1.2" />
          <circle cx="5.5" cy="22.5" r="1.1" fill="#38487E" />
        </svg>
        <svg
          aria-hidden="true"
          viewBox="0 0 28 28"
          fill="none"
          style={{ position: "absolute", bottom: 15, right: 15, width: 22, height: 22, opacity: 0.56, pointerEvents: "none", zIndex: 1 }}
        >
          <path d="M26 12 V24 C26 25.1 25.1 26 24 26 H12" stroke="#B08A4E" strokeWidth="1.2" />
          <circle cx="22.5" cy="22.5" r="1.1" fill="#38487E" />
        </svg>

        {/* Subtle Folio Inscription (top-left) */}
        <div
          className="loading-folio-mark"
          data-tauri-drag-region
          style={{
            position: "absolute",
            top: 20,
            left: 34,
            zIndex: 2,
            display: "flex",
            alignItems: "center",
            gap: 6,
            fontSize: 10,
            letterSpacing: "0.24em",
            textTransform: "uppercase",
            color: "#9A7A48",
            fontFamily: "var(--font-grimoire)",
            userSelect: "none",
          }}
        >
          <span aria-hidden="true" style={{ color: "#38487E" }}>✦</span>
          <span>THE JOURNEY OF ELAINA · VOL. I</span>
        </div>

        {/* Native Window Controls (top-right, high contrast on sunlit parchment) */}
        <div data-loading-window-controls style={{ position: "absolute", top: 14, right: 18, zIndex: 5 }}>
          <WindowControls onQuit={onQuit} variant="parchment" />
        </div>

        {/* Canon Props & Robed Marginalia Layer (pure multiply blend on sunlit cotton parchment) */}
        <img
          src={elainaPropHat}
          alt=""
          aria-hidden="true"
          className="loading-decor-prop"
          style={{
            position: "absolute",
            left: 26,
            top: 58,
            width: 146,
            height: "auto",
            opacity: 0.42,
            mixBlendMode: "multiply",
            filter: "sepia(0.16) saturate(0.90) contrast(1.04)",
            pointerEvents: "none",
            userSelect: "none",
            zIndex: 0,
          }}
        />
        <img
          src={elainaPropBroom}
          alt=""
          aria-hidden="true"
          className="loading-decor-prop"
          style={{
            position: "absolute",
            left: 22,
            bottom: 48,
            width: 220,
            height: "auto",
            transform: "rotate(6deg)",
            opacity: 0.50,
            mixBlendMode: "multiply",
            filter: "sepia(0.14) saturate(0.92) contrast(1.04)",
            pointerEvents: "none",
            userSelect: "none",
            zIndex: 0,
          }}
        />
        <img
          src={elainaPropWand}
          alt=""
          aria-hidden="true"
          className="loading-decor-prop"
          style={{
            position: "absolute",
            right: 34,
            top: 84,
            width: 180,
            height: "auto",
            transform: "rotate(-26deg)",
            opacity: 0.50,
            mixBlendMode: "multiply",
            filter: "sepia(0.14) saturate(0.92) contrast(1.05)",
            pointerEvents: "none",
            userSelect: "none",
            zIndex: 0,
          }}
        />
        <img
          src={elainaLineartRobed}
          alt=""
          aria-hidden="true"
          className="loading-decor-robed"
          style={{
            position: "absolute",
            right: 14,
            bottom: 12,
            width: 228,
            height: "auto",
            opacity: 0.34,
            mixBlendMode: "multiply",
            filter: "sepia(0.14) saturate(0.88) contrast(1.04)",
            pointerEvents: "none",
            userSelect: "none",
            zIndex: 0,
          }}
        />

        {/* Main Center Content (Guaranteed zero overflow at 520x520) */}
        <div
          data-loading-content
          style={{
            position: "relative",
            zIndex: 2,
            width: "100%",
            flex: 1,
            minHeight: 0,
            overflow: "hidden",
            padding: "40px 28px 18px",
            cursor: "default",
          }}
        >
          <div
            className="loading-composition"
            style={{
              height: "100%",
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            {/* Central Interactive Star-Brooch Logo (clicking skips splash cleanly) */}
            <button
              type="button"
              className="loading-medallion"
              data-skip-engine-loading
              data-no-drag
              disabled={fadingOut}
              onClick={handleSkipLoading}
              aria-label="点击星辰徽章，略过扉页先进入"
              title="点击徽章略过扉页进入（引擎将在后台继续就绪）"
            >
              <span className="sr-only">✦ 点击徽章略过扉页进入</span>
              <svg
                aria-hidden="true"
                viewBox="0 0 192 210"
                fill="none"
                style={{ position: "absolute", inset: 0, width: "100%", height: "100%", pointerEvents: "none" }}
              >
                {/* Outer engraved brass rings */}
                <circle cx="96" cy="88" r="82" stroke="#C5A265" strokeWidth="1" strokeOpacity="0.48" />
                <circle cx="96" cy="88" r="76" stroke="#C5A265" strokeWidth="0.7" strokeDasharray="3 4" strokeOpacity="0.42" />
                {/* 6-Point Star Brooch Halo (canon hexagram behind portrait) */}
                <polygon
                  points="96,12 162,126 30,126"
                  stroke="#B08A4E"
                  strokeWidth="0.95"
                  strokeOpacity="0.34"
                  fill="none"
                />
                <polygon
                  points="96,164 30,50 162,50"
                  stroke="#B08A4E"
                  strokeWidth="0.95"
                  strokeOpacity="0.34"
                  fill="none"
                />
                {/* Inner medallion ring */}
                <circle cx="96" cy="88" r="65" fill="#FBF7EE" stroke="#C5A265" strokeWidth="1.4" strokeOpacity="0.78" />
                {/* Subtle crimson ruby bead studs at side arcs */}
                <circle cx="19" cy="88" r="2.2" fill="#9B4152" fillOpacity="0.78" />
                <circle cx="173" cy="88" r="2.2" fill="#9B4152" fillOpacity="0.78" />
                {/* 3 Canon Sapphire Teardrop Gems hanging below medallion */}
                <path d="M74 167 C71 174 71 180 74 184 C77 180 77 174 74 167 Z" fill="#38487E" fillOpacity="0.78" />
                <path d="M96 171 C92 181 92 190 96 196 C100 190 100 181 96 171 Z" fill="#2E4278" fillOpacity="0.92" />
                <path d="M118 167 C115 174 115 180 118 184 C121 180 121 174 118 167 Z" fill="#38487E" fillOpacity="0.78" />
              </svg>

              {/* Dead-centered silky Elaina face portrait (.loading-avatar guarantees loaded img immediately) */}
              <div className="loading-avatar">
                <img
                  src={elainaLineartFace}
                  alt="Elaina"
                  style={{
                    width: "100%",
                    height: "100%",
                    objectFit: "cover",
                    pointerEvents: "none",
                    mixBlendMode: "multiply",
                  }}
                />
              </div>
            </button>

            {/* Compensated Dead-Centered Title */}
            <div
              className="loading-title"
              data-tauri-drag-region
              style={{
                fontFamily: "var(--font-display)",
                fontSize: 30,
                fontWeight: 600,
                letterSpacing: "0.38em",
                paddingLeft: "0.38em",
                color: "#2C241E",
                lineHeight: 1.2,
                marginBottom: 4,
              }}
            >
              伊蕾娜
            </div>
            <div
              className="loading-subtitle"
              data-tauri-drag-region
              style={{
                fontSize: 10.5,
                color: "#9A7A48",
                letterSpacing: "0.24em",
                paddingLeft: "0.24em",
                textTransform: "uppercase",
                marginBottom: 14,
                fontFamily: "var(--font-grimoire)",
                fontWeight: 600,
              }}
            >
              — LA SORCIÈRE DE CENDRE —
            </div>

            {/* Storybook Opening Quote (hairline brass rules + central lapis diamond) */}
            {launchMode !== "dev" && (
              <div className="loading-quote" data-tauri-drag-region>
                <div style={{ display: "flex", alignItems: "center", gap: 10, opacity: 0.72 }}>
                  <span style={{ flex: 1, height: 1, background: "linear-gradient(90deg, transparent, #C5A265)" }} />
                  <span style={{ width: 6, height: 6, transform: "rotate(45deg)", background: "#38487E", display: "inline-block" }} />
                  <span style={{ flex: 1, height: 1, background: "linear-gradient(90deg, #C5A265, transparent)" }} />
                </div>
                <div
                  className="loading-quote-body"
                  style={{
                    padding: "11px 18px",
                    minHeight: 52,
                    fontSize: 14,
                    lineHeight: 1.85,
                    color: "#3C312A",
                    fontFamily: "var(--font-serif)",
                    textAlign: "center",
                    letterSpacing: "0.03em",
                  }}
                >
                  「{displayedText}
                  {!textDone && (
                    <span
                      style={{
                        display: "inline-block",
                        width: 2,
                        height: "1.05em",
                        background: "#38487E",
                        marginLeft: 2,
                        animation: "ls-cursor-blink 0.8s ease-in-out infinite",
                        verticalAlign: "middle",
                      }}
                    />
                  )}
                  」
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 10, opacity: 0.72 }}>
                  <span style={{ flex: 1, height: 1, background: "linear-gradient(90deg, transparent, #C5A265)" }} />
                  <span style={{ width: 5, height: 5, transform: "rotate(45deg)", background: "#B08A4E", display: "inline-block" }} />
                  <span style={{ flex: 1, height: 1, background: "linear-gradient(90deg, #C5A265, transparent)" }} />
                </div>
              </div>
            )}

            {/* Developer Mode Step List & Mini Log */}
            <LoadingSteps steps={steps} devLogs={devLogs} launchMode={launchMode} />

            {/* 5-Stage Journey Ribbon + Progressbar + Single Star Skip Button */}
            <div
              className="loading-progress"
              style={{
                width: 440,
                maxWidth: "100%",
                display: "flex",
                flexDirection: "column",
                gap: 8,
              }}
            >
              {/* Five-stage grimoire milestone dots */}
              <div
                className="loading-stage-labels"
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(5, minmax(0, 1fr))",
                  gap: 4,
                  textAlign: "center",
                  fontSize: 11,
                  fontFamily: "var(--font-serif)",
                }}
              >
                {JOURNEY_STAGES.map((stageName, idx) => {
                  const reached = idx < completedStages;
                  const active = idx === completedStages - 1;
                  return (
                    <div key={stageName} style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 4 }}>
                      <span
                        aria-hidden="true"
                        style={{
                          width: active ? 10 : 7,
                          height: active ? 10 : 7,
                          transform: "rotate(45deg)",
                          borderRadius: 1.5,
                          background: reached ? "#38487E" : "#EFE7D6",
                          border: `1.5px solid ${reached ? "#38487E" : "#C5A265"}`,
                          boxShadow: active ? "0 0 0 3px rgba(56,72,126,0.16)" : "none",
                          transition: "all 0.25s ease",
                        }}
                      />
                      <span style={{ color: active ? "#2C241E" : reached ? "#5D5045" : "#9A8B7C", fontWeight: active ? 600 : 400 }}>
                        {stageName}
                      </span>
                    </div>
                  );
                })}
              </div>

              {/* Accessible progressbar */}
              <div
                role="progressbar"
                aria-label="启动阶段进度"
                aria-valuenow={doneCount}
                aria-valuemin={0}
                aria-valuemax={totalSteps}
                style={{
                  height: 4,
                  borderRadius: 99,
                  background: "rgba(182, 154, 108, 0.26)",
                  overflow: "hidden",
                  position: "relative",
                }}
              >
                <div
                  style={{
                    height: "100%",
                    borderRadius: 99,
                    background: "linear-gradient(90deg, #B08A4E 0%, #38487E 100%)",
                    width: `${progress * 100}%`,
                    transition: "width 0.45s cubic-bezier(.4,0,.2,1)",
                    position: "relative",
                  }}
                >
                  {progress > 0 && progress < 1 && (
                    <div
                      style={{
                        position: "absolute",
                        top: 0,
                        bottom: 0,
                        width: "36%",
                        background: "linear-gradient(90deg, transparent, rgba(255,253,246,0.65), transparent)",
                        animation: "ls-bar-shine 1.4s linear infinite",
                      }}
                    />
                  )}
                </div>
              </div>

              {/* Clean Centered Bottom Status Line (skip action integrated into central Star-Brooch logo) */}
              <div
                style={{
                  display: "flex",
                  flexDirection: "column",
                  alignItems: "center",
                  textAlign: "center",
                  gap: 2,
                }}
              >
                <div
                  className="loading-poetic"
                  style={{
                    fontSize: 12.5,
                    color: "#4B3F36",
                    fontFamily: "var(--font-serif)",
                    fontWeight: 500,
                    whiteSpace: "nowrap",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    maxWidth: "100%",
                  }}
                >
                  {getPoeticProgressText()}
                </div>
                <div
                  role="status"
                  title={currentStep?.sublabel ?? failedStep?.sublabel}
                  style={{
                    fontSize: 11,
                    color: failedStep ? "#A13E4C" : "#7B6D5F",
                    fontFamily: "var(--font-sans)",
                  }}
                >
                  {currentStep?.sublabel ?? failedStep?.sublabel ?? `${doneCount}/${totalSteps} 阶段就绪 · 模型与语音已备妥`}
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </>
  );
}
