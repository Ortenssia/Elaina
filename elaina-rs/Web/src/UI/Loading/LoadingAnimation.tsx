import React from "react";

export function Spinner({ size = 18, color = "#c4a8f5" }: { size?: number; color?: string }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      style={{
        animation: "ls-spin 0.9s linear infinite",
        flexShrink: 0,
      }}
    >
      <circle cx="12" cy="12" r="10" stroke={color} strokeWidth="3" strokeOpacity="0.25" />
      <path
        d="M12 2a10 10 0 0 1 10 10"
        stroke={color}
        strokeWidth="3"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function CheckIcon({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" style={{ flexShrink: 0 }}>
      <circle cx="12" cy="12" r="10" fill="#7c5cbf" fillOpacity="0.4" />
      <path d="M7 12.5l3.5 3.5L17 9" stroke="#c4a8f5" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

export function ErrorIcon({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" style={{ flexShrink: 0 }}>
      <circle cx="12" cy="12" r="10" fill="#7f1d1d" fillOpacity="0.5" />
      <path d="M9 9l6 6M15 9l-6 6" stroke="#f87171" strokeWidth="2.2" strokeLinecap="round" />
    </svg>
  );
}

export function PendingIcon({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" style={{ flexShrink: 0 }}>
      <circle cx="12" cy="12" r="10" stroke="#ffffff" strokeWidth="2" strokeOpacity="0.15" />
    </svg>
  );
}

export const LoadingStyles: React.FC = () => {
  return (
    <style>{`
      @keyframes ls-spin { to { transform: rotate(360deg); } }
      @keyframes ls-float {
        0%, 100% { transform: translateY(0px); }
        50%       { transform: translateY(-8px); }
      }
      @keyframes ls-shimmer {
        0%   { background-position: -200% center; }
        100% { background-position:  200% center; }
      }
      @keyframes ls-pulse-ring {
        0%   { transform: scale(0.92); opacity: 0.7; }
        50%  { transform: scale(1.05); opacity: 0.3; }
        100% { transform: scale(0.92); opacity: 0.7; }
      }
      @keyframes ls-fade-in {
        from { opacity: 0; transform: translateY(6px); }
        to   { opacity: 1; transform: translateY(0); }
      }
      @keyframes ls-bar-shine {
        0%   { left: -40%; }
        100% { left: 120%; }
      }
      .ls-step-enter {
        animation: ls-fade-in 0.35s ease forwards;
      }
    `}</style>
  );
};
