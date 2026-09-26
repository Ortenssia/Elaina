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
      .loading-composition > * { flex-shrink: 0; }
      .loading-avatar { width: clamp(36px, 9vh, 64px) !important; height: clamp(36px, 9vh, 64px) !important; margin-bottom: 12px !important; }
      .loading-quote { padding: 10px 20px !important; margin-bottom: 12px !important; max-height: none; }
      .loading-star-orbit { width: clamp(72px, 18vh, 116px) !important; height: clamp(72px, 18vh, 116px) !important; }
      .loading-star-orbit svg { max-width: 100%; max-height: 100%; pointer-events: none; }
      [data-skip-engine-loading]:focus-visible { outline: 2px solid #e8d5ff; outline-offset: 4px; }
      .loading-poetic { margin-bottom: 4px !important; }
      .loading-progress [role=status] { overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow-wrap: anywhere; }
      .loading-dev-steps { max-height: 120px; overflow: hidden; }
      .loading-dev-console { height: 48px !important; overflow: hidden !important; }
      @media (max-height: 650px) {
        .loading-dev-steps { display: none !important; }
        .loading-avatar { width: 48px !important; height: 48px !important; margin-bottom: 8px !important; }
        .loading-quote { font-size: 12px !important; line-height: 1.5 !important; max-width: 520px !important; }
      }
      @media (max-height: 520px) {
        .loading-quote, .loading-dev-console { display: none !important; }
        .loading-composition { gap: 0; }
        .loading-avatar { width: 36px !important; height: 36px !important; margin-bottom: 4px !important; }
        .loading-star-orbit { width: 64px !important; height: 64px !important; margin-bottom: 2px !important; }
      }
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
