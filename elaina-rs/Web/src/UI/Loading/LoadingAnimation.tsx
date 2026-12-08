import React from "react";

export function Spinner({ size = 16, color = "#38487E" }: { size?: number; color?: string }) {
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
      <circle cx="12" cy="12" r="9.5" stroke={color} strokeWidth="2.5" strokeOpacity="0.22" />
      <path
        d="M12 2.5a9.5 9.5 0 0 1 9.5 9.5"
        stroke={color}
        strokeWidth="2.5"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function CheckIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" style={{ flexShrink: 0 }}>
      <circle cx="12" cy="12" r="9.5" fill="#38487E" fillOpacity="0.14" stroke="#38487E" strokeOpacity="0.35" strokeWidth="1.2" />
      <path d="M7.5 12.4l3 3 6-6.2" stroke="#38487E" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

export function ErrorIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" style={{ flexShrink: 0 }}>
      <circle cx="12" cy="12" r="9.5" fill="#A13E4C" fillOpacity="0.14" stroke="#A13E4C" strokeOpacity="0.4" strokeWidth="1.2" />
      <path d="M9 9l6 6M15 9l-6 6" stroke="#A13E4C" strokeWidth="2.1" strokeLinecap="round" />
    </svg>
  );
}

export function PendingIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" style={{ flexShrink: 0 }}>
      <circle cx="12" cy="12" r="9.5" stroke="#B08A4E" strokeWidth="1.6" strokeOpacity="0.36" />
    </svg>
  );
}

export const LoadingStyles: React.FC = () => {
  return (
    <style>{`
      .loading-composition > * { flex-shrink: 0; }
      .loading-medallion {
        position: relative;
        width: 176px;
        height: 192px;
        margin-bottom: 6px;
        padding: 0;
        border: none;
        background: transparent;
        border-radius: 9999px;
        cursor: pointer;
        transition: transform 0.22s cubic-bezier(0.22, 1, 0.36, 1), filter 0.22s ease;
      }
      .loading-medallion:hover:not(:disabled) {
        transform: scale(1.035);
        filter: drop-shadow(0 6px 16px rgba(176, 138, 78, 0.28));
      }
      .loading-medallion:active:not(:disabled) {
        transform: scale(0.975);
      }
      .loading-medallion:disabled {
        cursor: default;
      }
      .loading-avatar {
        position: absolute;
        left: 50%;
        top: 21px;
        transform: translateX(-50%);
        width: 118px;
        height: 118px;
        border-radius: 9999px;
        overflow: hidden;
        display: flex;
        align-items: center;
        justify-content: center;
      }
      .loading-quote {
        max-width: 540px;
        width: 100%;
        margin-bottom: 18px;
      }
      [data-skip-engine-loading]:focus-visible {
        outline: 2px solid #38487E;
        outline-offset: 3px;
      }
      .loading-progress [role=status] {
        overflow: hidden;
        display: -webkit-box;
        -webkit-line-clamp: 2;
        -webkit-box-orient: vertical;
        overflow-wrap: anywhere;
      }
      .loading-dev-steps { max-height: 120px; overflow: hidden; }
      .loading-dev-console { height: 48px !important; overflow: hidden !important; }

      @media (max-width: 720px), (max-height: 620px) {
        .loading-decor-prop { opacity: 0.24 !important; transform: scale(0.76); }
        .loading-decor-robed { opacity: 0.22 !important; width: 150px !important; }
        .loading-medallion { width: 132px; height: 144px; margin-bottom: 4px; }
        .loading-avatar { top: 16px; width: 88px; height: 88px; }
        .loading-title { font-size: 24px !important; }
        .loading-subtitle { margin-bottom: 10px !important; font-size: 9.5px !important; }
        .loading-quote { margin-bottom: 10px !important; }
        .loading-quote-body { font-size: 12.5px !important; line-height: 1.55 !important; padding: 6px 8px !important; }
        .loading-dev-steps { display: none !important; }
      }

      @media (max-height: 550px) {
        .loading-decor-prop, .loading-decor-robed, .loading-folio-mark { display: none !important; }
        .loading-medallion { width: 96px; height: 104px; margin-bottom: 2px; }
        .loading-avatar { top: 12px; width: 64px; height: 64px; }
        .loading-title { font-size: 20px !important; }
        .loading-subtitle { margin-bottom: 6px !important; }
        .loading-quote, .loading-dev-console { display: none !important; }
        .loading-stage-labels { display: none !important; }
      }

      @keyframes ls-spin { to { transform: rotate(360deg); } }
      @keyframes ls-halo-spin { to { transform: rotate(360deg); } }
      @keyframes ls-fade-in {
        from { opacity: 0; transform: translateY(6px); }
        to   { opacity: 1; transform: translateY(0); }
      }
      @keyframes ls-cursor-blink {
        0%, 100% { opacity: 0.85; }
        50% { opacity: 0.15; }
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
