import React from "react";
import { LoadingStep } from "../LoadingScreen";
import { Spinner, CheckIcon, ErrorIcon, PendingIcon } from "./LoadingAnimation";

interface LoadingStepsProps {
  steps: LoadingStep[];
  devLogs: string[];
  launchMode: "prod" | "dev";
}

export const LoadingSteps: React.FC<LoadingStepsProps> = ({ steps, devLogs, launchMode }) => {
  if (launchMode !== "dev") {
    return null;
  }

  return (
    <>
      <div
        className="loading-dev-steps"
        style={{
          width: 360,
          maxWidth: "100%",
          display: "flex",
          flexDirection: "column",
          gap: 6,
          marginBottom: 10,
        }}
      >
        {steps.map((step, idx) => (
          <div
            key={step.id}
            className="ls-step-enter"
            style={{
              display: "flex",
              alignItems: "center",
              gap: 10,
              padding: "6px 12px",
              background:
                step.status === "loading"
                  ? "rgba(56,72,126,0.08)"
                  : step.status === "done"
                  ? "rgba(251,247,238,0.88)"
                  : step.status === "error"
                  ? "rgba(161,62,76,0.09)"
                  : "rgba(239,231,214,0.55)",
              borderRadius: 10,
              border: `1px solid ${
                step.status === "loading"
                  ? "rgba(56,72,126,0.34)"
                  : step.status === "done"
                  ? "rgba(197,162,101,0.38)"
                  : step.status === "error"
                  ? "rgba(161,62,76,0.38)"
                  : "rgba(182,154,108,0.24)"
              }`,
              transition: "all 0.25s ease",
              animationDelay: `${idx * 0.05}s`,
              animationFillMode: "both",
            }}
          >
            {step.status === "loading" && <Spinner />}
            {step.status === "done" && <CheckIcon />}
            {step.status === "error" && <ErrorIcon />}
            {step.status === "pending" && <PendingIcon />}
            <div style={{ flex: 1, minWidth: 0 }}>
              <div
                style={{
                  fontSize: 12,
                  fontWeight: 600,
                  color:
                    step.status === "done"
                      ? "#2F2722"
                      : step.status === "error"
                      ? "#A13E4C"
                      : step.status === "loading"
                      ? "#2C3A6B"
                      : "#8A7B6D",
                  letterSpacing: "0.02em",
                  whiteSpace: "nowrap",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                }}
              >
                {step.label}
              </div>
              {step.sublabel && step.status !== "pending" && (
                <div
                  style={{
                    fontSize: 10,
                    color: step.status === "error" ? "#A13E4C" : "#7B6D5F",
                    marginTop: 1,
                  }}
                >
                  {step.sublabel}
                </div>
              )}
            </div>
          </div>
        ))}
      </div>

      <div
        className="loading-dev-console"
        style={{
          width: 360,
          maxWidth: "100%",
          height: 54,
          background: "#EFE7D6",
          border: "1px solid rgba(182,154,108,0.42)",
          borderRadius: 10,
          padding: "6px 10px",
          fontFamily: "var(--font-mono)",
          fontSize: 10,
          color: "#38487E",
          overflowY: "auto",
          marginBottom: 10,
          boxShadow: "inset 0 1px 4px rgba(72,54,34,0.10)",
          textAlign: "left",
          display: "flex",
          flexDirection: "column",
          gap: 3,
        }}
      >
        {devLogs.length === 0 ? (
          <div style={{ color: "#8A7B6D" }}>初始化调试控制台...</div>
        ) : (
          devLogs.slice(-2).map((log, idx) => (
            <div key={idx} style={{ wordBreak: "break-all", lineHeight: 1.35 }}>
              {log}
            </div>
          ))
        )}
      </div>
    </>
  );
};
