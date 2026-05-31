import React, { useRef, useEffect } from "react";
import { LoadingStep } from "../LoadingScreen";
import { Spinner, CheckIcon, ErrorIcon, PendingIcon } from "./LoadingAnimation";

interface LoadingStepsProps {
  steps: LoadingStep[];
  devLogs: string[];
  launchMode: "prod" | "dev";
}

export const LoadingSteps: React.FC<LoadingStepsProps> = ({ steps, devLogs, launchMode }) => {
  const consoleBottomRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (consoleBottomRef.current) {
      consoleBottomRef.current.scrollIntoView({ behavior: "smooth" });
    }
  }, [devLogs]);

  if (launchMode !== "dev") {
    return null;
  }

  return (
    <>
      <div style={{
        width: 300, display: "flex", flexDirection: "column", gap: 8, marginBottom: 16,
      }}>
        {steps.map((step, idx) => (
          <div
            key={step.id}
            className="ls-step-enter"
            style={{
              display: "flex", alignItems: "center", gap: 10,
              padding: "8px 12px",
              background: step.status === "loading"
                ? "rgba(124,92,191,0.12)"
                : step.status === "done"
                ? "rgba(124,92,191,0.06)"
                : step.status === "error"
                ? "rgba(127,29,29,0.12)"
                : "rgba(255,255,255,0.03)",
              borderRadius: 8,
              border: `1px solid ${
                step.status === "loading" ? "rgba(196,168,245,0.2)"
                : step.status === "done"   ? "rgba(124,92,191,0.2)"
                : step.status === "error"  ? "rgba(248,113,113,0.2)"
                : "rgba(255,255,255,0.06)"
              }`,
              transition: "all 0.3s ease",
              animationDelay: `${idx * 0.06}s`,
              animationFillMode: "both",
            }}
          >
            {step.status === "loading"  && <Spinner />}
            {step.status === "done"     && <CheckIcon />}
            {step.status === "error"    && <ErrorIcon />}
            {step.status === "pending"  && <PendingIcon />}
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{
                fontSize: 12, fontWeight: 600,
                color: step.status === "done"   ? "rgba(196,168,245,0.9)"
                     : step.status === "error"  ? "rgba(248,113,113,0.9)"
                     : step.status === "loading" ? "#e8d5ff"
                     : "rgba(255,255,255,0.35)",
                letterSpacing: "0.03em",
                whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis",
              }}>
                {step.label}
              </div>
              {step.sublabel && step.status !== "pending" && (
                <div style={{
                  fontSize: 10, color: step.status === "error" ? "rgba(248,113,113,0.6)" : "rgba(196,168,245,0.4)",
                  marginTop: 1,
                }}>
                  {step.sublabel}
                </div>
              )}
            </div>
          </div>
        ))}
      </div>

      <div style={{
        width: 300,
        height: 95,
        background: "rgba(0,0,0,0.65)",
        border: "1px solid rgba(196,168,245,0.2)",
        borderRadius: 10,
        padding: "8px 12px",
        fontFamily: "monospace",
        fontSize: 10,
        color: "#4ade80",
        overflowY: "auto",
        marginBottom: 16,
        boxShadow: "inset 0 0 10px rgba(0,0,0,0.85)",
        textAlign: "left",
        display: "flex",
        flexDirection: "column",
        gap: 4,
      }}>
        {devLogs.length === 0 ? (
          <div style={{ color: "rgba(196,168,245,0.4)" }}>初始化调试控制台...</div>
        ) : (
          devLogs.map((log, idx) => (
            <div key={idx} style={{ wordBreak: "break-all", lineHeight: 1.4 }}>
              {log}
            </div>
          ))
        )}
        <div ref={consoleBottomRef} />
      </div>
    </>
  );
};
