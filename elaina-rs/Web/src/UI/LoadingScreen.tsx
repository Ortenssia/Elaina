import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { convertFileSrc } from "@tauri-apps/api/core";
import { commandBus } from "../Service/commandBus";
import { LoadingStyles } from "./Loading/LoadingAnimation";
import { warmupOpeningPool, getRandomOpening, type Opening } from "../Service/openingGenerator";
import WindowControls from "./WindowControls";
import { LoadingSteps } from "./Loading/LoadingSteps";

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

export default function LoadingScreen({ actions, model }: Props) {
  const { steps, visible, launchMode = "prod" } = model;
  const { onAnimationEnd, onQuit = () => { void commandBus.quitApp().catch(() => getCurrentWindow().close()); } } = actions ?? {};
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
  const [avatarUrl, setAvatarUrl] = useState<string>("");

  useEffect(() => {
    let disposed = false;
    const loadAvatar = async () => {
      // Retry in case the Rust backend is still bootstrapping.
      for (let attempt = 0; attempt < 8; attempt++) {
        try {
          const path = await commandBus.getAvatarPath();
          if (!disposed) setAvatarUrl(convertFileSrc(path));
          return;
        } catch {
          if (attempt < 7) {
            await new Promise((r) => window.setTimeout(r, 1000));
          }
        }
      }
      if (!disposed) console.warn("Failed to load avatar path after retries");
    };
    void loadAvatar();
    return () => { disposed = true; };
  }, []);

  const getPoeticProgressText = () => {
    const total = steps.length;
    const done = steps.filter((s) => s.status === "done").length;
    const progressVal = total > 0 ? done / total : 0;
    if (progressVal < 0.25) return "旅行开始，正在翻开冒险日志...";
    if (progressVal < 0.5) return "整理行囊，调配备用魔法药剂...";
    if (progressVal < 0.75) return "感知周围的以太流，唤醒魔法声带...";
    return "灰之魔女伊蕾娜，降临！";
  };

  useEffect(() => {
    if (launchMode === "dev" && visible) {
      const logs: string[] = [];
      steps.forEach((s) => {
        if (s.status === "loading") {
          logs.push(`[${new Date().toLocaleTimeString()}] [BOOTING] Loading service: "${s.id}" - ${s.label}...`);
        } else if (s.status === "done") {
          logs.push(`[${new Date().toLocaleTimeString()}] [SUCCESS] Ready: "${s.id}" -> ${s.sublabel || "active"}`);
        } else if (s.status === "error") {
          logs.push(`[${new Date().toLocaleTimeString()}] [FAIL] Error in: "${s.id}" -> ${s.sublabel || "failed"}`);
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

  const finishLoading = useCallback((fadeMs: number) => {
    if (completionRef.current) return;
    completionRef.current = true;
    setFadingOut(true);
    finishTimerRef.current = window.setTimeout(() => {
      finishTimerRef.current = null;
      setHidden(true);
      onAnimationEndRef.current?.(opening);
    }, fadeMs);
  }, [opening]);

  useEffect(() => () => {
    if (finishTimerRef.current !== null) window.clearTimeout(finishTimerRef.current);
  }, []);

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

  const allDone = steps.length > 0 && steps.every((s) => s.background || s.status === "done" || s.status === "error");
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
  const currentStep = steps.find(step => step.status === "loading" || step.status === "pending");
  const failedStep = steps.find(step => step.status === "error");

  return (
    <>
      <LoadingStyles />

      <div
        style={{
          position: "fixed",
          overflow: "hidden",
          inset: 0,
          zIndex: 20000,
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          justifyContent: "flex-start",
          background: "linear-gradient(160deg, rgba(240,243,248,0.92) 0%, rgba(226,233,243,0.90) 55%, rgba(212,223,238,0.90) 100%)",
          backdropFilter: "blur(24px) saturate(1.3)",
          color: "#1B2230",
          transition: "opacity 0.7s ease",
          opacity: fadingOut ? 0 : 1,
          pointerEvents: fadingOut ? "none" : "auto",
          cursor: "move",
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
        <div data-loading-window-controls style={{ position: "absolute", top: 12, right: 16, zIndex: 2 }}>
          <WindowControls onQuit={onQuit} />
        </div>
        <div data-loading-content style={{ width: "100%", flex: 1, minHeight: 0, overflow: "hidden", padding: "48px 20px 12px", cursor: "default" }}>
        <div className="loading-composition" style={{ height: "100%", display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center" }}>
        {/* Ashen mist & ruri-iro ambient wash */}
        <div style={{
          position: "absolute", width: 320, height: 320, borderRadius: "50%",
          background: "radial-gradient(circle, rgba(59,108,196,0.12) 0%, transparent 70%)",
          top: "10%", left: "50%", transform: "translateX(-50%)",
          animation: "ls-pulse-ring 4s ease-in-out infinite",
          pointerEvents: "none",
        }} />
        <div style={{
          position: "absolute", width: 220, height: 220, borderRadius: "50%",
          background: "radial-gradient(circle, rgba(116,154,216,0.12) 0%, transparent 70%)",
          bottom: "15%", right: "20%",
          animation: "ls-pulse-ring 5s ease-in-out infinite 1s",
          pointerEvents: "none",
        }} />

        {/* Mascot avatar orb */}
        <div className="loading-avatar" style={{
          width: 76, height: 76, borderRadius: "50%",
          background: "linear-gradient(135deg, #EEF2F8 0%, #DCE4F0 100%)",
          border: "1px solid rgba(255,255,255,0.65)",
          boxShadow: "0 0 0 1px rgba(39,53,80,0.14), 0 10px 28px rgba(18,28,48,0.14)",
          display: "flex", alignItems: "center", justifyContent: "center",
          marginBottom: 18,
          animation: "ls-float 3s ease-in-out infinite",
          flexShrink: 0,
          overflow: "hidden",
        }}
        data-tauri-drag-region
        >
          {avatarUrl && (
            <img
              src={avatarUrl}
              alt="Elaina"
              style={{ width: "100%", height: "100%", objectFit: "cover", borderRadius: "50%", pointerEvents: "none" }}
            />
          )}
        </div>

        {/* Title */}
        <div style={{
          fontFamily: "var(--font-serif)",
          fontSize: 24, fontWeight: 600, letterSpacing: "0.08em",
          color: "#1B2230",
          marginBottom: 4,
        }}
        data-tauri-drag-region
        >
          伊蕾娜
        </div>
        <div style={{
          fontSize: 11, color: "#637086", letterSpacing: "0.22em",
          textTransform: "uppercase", marginBottom: 18, fontFamily: "var(--font-sans)", fontWeight: 500,
        }}>
          ELAINA COMPANION
        </div>

        {/* Opening quote typewriter */}
        {launchMode !== "dev" && (
          <div className="loading-quote" style={{
            maxWidth: 400,
            minHeight: 64,
            padding: "18px 24px",
            background: "rgba(244,247,252,0.72)",
            border: "1px solid rgba(255,255,255,0.58)",
            borderRadius: 16,
            fontSize: 14,
            lineHeight: 1.85,
            color: "#1E2636",
            fontFamily: "var(--font-serif)",
            marginBottom: 28,
            textAlign: "center",
            letterSpacing: "0.02em",
            position: "relative",
            boxShadow: "0 0 0 1px rgba(39,53,80,0.10), 0 8px 24px rgba(18,28,48,0.09)",
            backdropFilter: "blur(16px)",
            flexShrink: 0,
          }}
          data-tauri-drag-region
          >
            <span style={{
              position: "absolute",
              left: 12,
              top: 4,
              color: "rgba(59,108,196,0.24)",
              fontSize: 30,
              fontFamily: "Georgia, serif",
              pointerEvents: "none",
              userSelect: "none",
            }}>“</span>

            <div style={{ padding: "0 10px", wordBreak: "break-all" }}>
              {displayedText}
              {!textDone && (
                <span style={{
                  display: "inline-block",
                  width: 2,
                  height: "1.1em",
                  background: "#3B6CC4",
                  marginLeft: 2,
                  animation: "ls-pulse-ring 0.8s ease-in-out infinite",
                  verticalAlign: "middle",
                }} />
              )}
            </div>

            <span style={{
              position: "absolute",
              right: 12,
              bottom: -2,
              color: "rgba(59,108,196,0.24)",
              fontSize: 30,
              fontFamily: "Georgia, serif",
              pointerEvents: "none",
              userSelect: "none",
            }}>”</span>
          </div>
        )}

        {/* Step list or Magic Circle */}
        <LoadingSteps steps={steps} devLogs={devLogs} launchMode={launchMode} />

        <div className="loading-magic" style={{ display: "flex", flexDirection: "column", alignItems: "center", marginBottom: 8, width: 300, maxWidth: "100%" }}>
            <div className="loading-star-orbit" style={{ position: "relative", width: 124, height: 124, marginBottom: 8, display: "flex", alignItems: "center", justifyContent: "center" }}>
              <svg width="124" height="124" viewBox="0 0 140 140" style={{ position: "absolute", animation: "ls-spin 10s linear infinite" }}>
                <circle cx="70" cy="70" r="60" stroke="#3B6CC4" strokeWidth="1.2" fill="none" strokeDasharray="4 14" strokeOpacity="0.38" />
              </svg>
              <svg width="104" height="104" viewBox="0 0 120 120" style={{ position: "absolute", animation: "ls-spin 6s linear infinite reverse" }}>
                <circle cx="60" cy="60" r="48" stroke="#48556A" strokeWidth="1.2" fill="none" strokeDasharray="16 12 4 12" strokeOpacity="0.22" />
              </svg>
              <button type="button" data-skip-engine-loading disabled={fadingOut}
                onClick={handleSkipLoading} aria-label="点击星星，先进入" title="先进入，引擎将在后台继续加载"
                style={{ border: "1px solid rgba(59,108,196,0.32)", padding: 0, color: "#3B6CC4", cursor: "pointer", zIndex: 1,
                width: 54, height: 54, borderRadius: "50%",
                background: "rgba(59,108,196,0.10)",
                animation: "ls-pulse-ring 2.4s ease-in-out infinite",
                display: "flex", alignItems: "center", justifyContent: "center",
                fontSize: 20, fontFamily: "var(--font-serif)",
              }}>
                <span aria-hidden="true">✦</span>
              </button>
            </div>
            <div className="loading-poetic" style={{
              fontSize: 13,
              color: "#3F4B5E",
              fontWeight: 500,
              letterSpacing: "0.02em",
              marginBottom: 14,
              fontFamily: "var(--font-serif)",
              height: 20,
              textAlign: "center",
            }}>
              {getPoeticProgressText()}
            </div>
          </div>

        {/* Progress bar */}
        <div className="loading-progress" style={{ width: 300, maxWidth: "100%", marginBottom: 8 }}>
          <div role="progressbar" aria-label="启动阶段进度" aria-valuenow={doneCount} aria-valuemin={0} aria-valuemax={totalSteps} style={{
            height: 4, borderRadius: 99,
            background: "rgba(39,53,80,0.10)",
            overflow: "hidden", position: "relative",
          }}>
            <div style={{
              height: "100%", borderRadius: 99,
              background: "linear-gradient(90deg, #3B6CC4, #6394E6)",
              width: `${progress * 100}%`,
              transition: "width 0.5s cubic-bezier(.4,0,.2,1)",
              position: "relative",
            }}>
              {progress > 0 && progress < 1 && (
                <div style={{
                  position: "absolute", top: 0, bottom: 0, width: "40%",
                  background: "linear-gradient(90deg, transparent, rgba(255,255,255,0.5), transparent)",
                  animation: "ls-bar-shine 1.4s linear infinite",
                }} />
              )}
            </div>
          </div>
          <div style={{
            display: "flex", justifyContent: "space-between", marginTop: 6,
            fontSize: 10.5, color: "#637086", fontFamily: "var(--font-mono)",
          }}>
            <span>{doneCount}/{totalSteps} 启动阶段完成</span>
            <span>{Math.round(progress * 100)}%</span>
          </div>
          <div role="status" title={currentStep?.sublabel ?? failedStep?.sublabel} style={{ marginTop: 8, fontSize: 12, color: failedStep ? "#B53844" : "#536074", fontFamily: "var(--font-sans)" }}>
            {currentStep?.sublabel ?? failedStep?.sublabel ?? "模型已就绪，语音试合成通过"}
          </div>
          {currentStep && <progress aria-label="当前阶段仍在加载" style={{ width: "100%", height: 4, accentColor: "#3B6CC4", marginTop: 6 }} />}
        </div>

        {/* Bottom hint */}
        <div style={{
          fontSize: 11, color: "#6E7B90", letterSpacing: "0.04em",
          fontFamily: "var(--font-sans)", marginTop: 4,
        }}>
          {progress >= 1 ? "准备就绪，即将进入..." : "点击星标先进入，语音引擎将在后台继续准备"}
        </div>

        </div>
        </div>
      </div>
    </>
  );
}
