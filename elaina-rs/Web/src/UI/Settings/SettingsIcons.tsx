import type { SettingsTab } from "../../Service/settingsTypes";

interface IconProps {
  className?: string;
}

/**
 * Cohesive thin antique-gold + lapis SVG glyphs for the Settings grimoire shell.
 * Matches StarBroochArc & SpeechBubble stroke craft (zero emoji / tech icons).
 */
export function SettingsTabIcon({ tab, className = "h-4 w-4" }: { tab: SettingsTab; className?: string }) {
  const shared: IconProps = { className };
  switch (tab) {
    case "life":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...shared}>
          <path d="M12 3.2 L14.1 9.4 L20.4 11.5 L14.1 13.6 L12 19.8 L9.9 13.6 L3.6 11.5 L9.9 9.4 Z" />
          <circle cx="12" cy="11.5" r="1.4" fill="#7CC2F0" stroke="none" />
        </svg>
      );
    case "wardrobe":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...shared}>
          <path d="M12 5.5 C12 4.2 13 3.4 14 3.8 C15 4.2 15 5.6 13.8 6.4 L12 7.6" />
          <path d="M12 7.6 L4.5 13.2 C3.6 13.9 4.1 15.2 5.2 15.2 H18.8 C19.9 15.2 20.4 13.9 19.5 13.2 L12 7.6 Z" />
          <path d="M7.5 15.2 L6.5 19.6 H17.5 L16.5 15.2" />
          <circle cx="12" cy="11.8" r="1.1" fill="#7CC2F0" stroke="none" />
        </svg>
      );
    case "memory":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...shared}>
          <path d="M4.5 5.5 C7.2 4.6 9.8 4.8 12 6.2 C14.2 4.8 16.8 4.6 19.5 5.5 V18.5 C16.8 17.6 14.2 17.8 12 19.2 C9.8 17.8 7.2 17.6 4.5 18.5 Z" />
          <path d="M12 6.2 V19.2" />
          <path d="M7.5 9.5 H9.8 M14.2 9.5 H16.5 M14.2 12.6 H16.5" strokeOpacity="0.72" />
        </svg>
      );
    case "preferences":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...shared}>
          <circle cx="12" cy="12" r="7.5" strokeOpacity="0.88" />
          <ellipse cx="12" cy="12" rx="7.5" ry="3.2" transform="rotate(-24 12 12)" strokeOpacity="0.55" />
          <circle cx="12" cy="12" r="1.6" fill="#7CC2F0" stroke="none" />
          <path d="M12 2.5 V4.5 M12 19.5 V21.5 M2.5 12 H4.5 M19.5 12 H21.5" strokeOpacity="0.7" />
        </svg>
      );
    case "models":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...shared}>
          <polygon points="12,3.4 19.6,7.8 19.6,16.2 12,20.6 4.4,16.2 4.4,7.8" strokeOpacity="0.86" />
          <circle cx="12" cy="12" r="2.6" />
          <path d="M12 3.4 V9.4 M19.6 16.2 L14.3 13.3 M4.4 16.2 L9.7 13.3" strokeOpacity="0.6" />
          <circle cx="12" cy="12" r="1" fill="#7CC2F0" stroke="none" />
        </svg>
      );
    case "system":
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...shared}>
          <circle cx="12" cy="12" r="3.2" />
          <circle cx="12" cy="12" r="7.2" strokeDasharray="2.6 2.6" strokeOpacity="0.75" />
          <path d="M12 2.5 V5 M12 19 V21.5 M2.5 12 H5 M19 12 H21.5" />
        </svg>
      );
    default:
      return null;
  }
}

export function AstrolabeCrestIcon({ className = "h-5 w-5" }: IconProps) {
  return (
    <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
      <circle cx="12" cy="12" r="9.2" stroke="#C4A265" strokeWidth="1.1" strokeOpacity="0.58" />
      <circle cx="12" cy="12" r="6.2" stroke="#DFC086" strokeWidth="0.9" strokeOpacity="0.4" strokeDasharray="2 2" />
      <path d="M12 3.6 L13.7 10.3 L20.4 12 L13.7 13.7 L12 20.4 L10.3 13.7 L3.6 12 L10.3 10.3 Z" fill="#DFC086" fillOpacity="0.9" />
      <circle cx="12" cy="12" r="1.6" fill="#7CC2F0" />
    </svg>
  );
}
