import type { SettingsTab } from "../../Service/settingsTypes";

interface IconProps {
  className?: string;
}

export type WitchGlyphKind =
  | "brooch"
  | "hat"
  | "book"
  | "astrolabe"
  | "wand"
  | "broom"
  | "quill"
  | "shield"
  | "eye"
  | "mic"
  | "bell"
  | "compass";

/**
 * Cohesive fine-line canonical Wandering Witch 24x24 glyphs.
 * Matches Elaina's C2C hat, hooded broomstick, Azure wand, and 6-point star brooch.
 */
export function WitchGlyph({
  kind,
  className = "h-4 w-4",
  accent = "#B08A4E",
}: {
  kind: WitchGlyphKind;
  className?: string;
  accent?: string;
}) {
  const shared = {
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.45,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    className,
    "aria-hidden": true as const,
  };

  switch (kind) {
    case "brooch":
      return (
        <svg {...shared}>
          <circle cx="12" cy="10.5" r="6.8" strokeOpacity="0.65" />
          <polygon points="12,4.4 17,13.2 7,13.2" fill="currentColor" fillOpacity="0.10" />
          <polygon points="12,16.6 7,7.8 17,7.8" fill="currentColor" fillOpacity="0.10" />
          <circle cx="12" cy="10.5" r="1.25" fill={accent} stroke="none" />
          <path d="M9 17.6 L9 19.6 M12 18.2 L12 20.8 M15 17.6 L15 19.6" stroke={accent} strokeWidth="1.4" />
        </svg>
      );
    case "hat":
      return (
        <svg {...shared}>
          <path
            d="M2.2 15.4 C3.6 13.4 6.2 13 8.2 13.4 L9.6 7.8 C11.4 4.8 15 4.4 17.8 6.4 L19.4 5.4 C18.2 7.2 16.8 8.2 15.6 9 L16.2 13.8 C18.4 14.2 20.6 15.6 21.8 17.2 C17.4 19.4 9.8 19.8 5.2 18 L6.2 16.4 L3.4 17 C2.6 16.5 2.2 16 2.2 15.4 Z"
            fill="currentColor"
            fillOpacity="0.12"
          />
          <path d="M8.3 13.4 C10.8 14.5 13.8 14.5 16.2 13.6" stroke={accent} strokeWidth="1.25" />
          <path d="M8.7 11.7 C11.2 12.8 13.8 12.4 15.8 11.4" stroke={accent} strokeWidth="0.95" strokeOpacity="0.8" />
          <path d="M19.3 5.6 V9.4" strokeWidth="0.95" />
          <circle cx="19.3" cy="7.4" r="0.65" fill="currentColor" stroke="none" />
          <circle cx="19.3" cy="11.4" r="1.8" fill="currentColor" fillOpacity="0.2" />
          <circle cx="19.3" cy="11.4" r="0.7" fill={accent} stroke="none" />
        </svg>
      );
    case "broom":
      return (
        <svg {...shared}>
          <path d="M20.4 4.4 C17.6 6.2 14.8 9.2 12.2 11.8" strokeWidth="1.5" />
          <path d="M11.6 10.6 L13.4 12.4" stroke={accent} strokeWidth="1.65" />
          <path
            d="M12.1 11.9 C9.6 11.4 7.4 12.6 6.1 14.8 L9.2 17.9 C11.4 16.6 12.6 14.4 12.1 11.9 Z"
            fill="currentColor"
            fillOpacity="0.22"
          />
          <path d="M6.4 15.1 C4.8 16.2 3.8 17.6 3.2 19.2 L4.8 20.8 C6.4 20.2 7.8 19.2 8.9 17.6" fill="currentColor" fillOpacity="0.10" />
          <path d="M7.6 16.4 L4.4 19.6" strokeWidth="1" strokeOpacity="0.78" />
          <path d="M12.9 12.5 C13.8 13.8 14.1 14.9 13.8 15.8" stroke={accent} strokeWidth="1.05" />
        </svg>
      );
    case "wand":
      return (
        <svg {...shared}>
          <circle cx="5.1" cy="18.9" r="1.65" fill={accent} fillOpacity="0.32" stroke={accent} strokeWidth="1.2" />
          <path d="M6.4 17.6 L10.8 13.2" strokeWidth="2.4" strokeLinecap="butt" />
          <path d="M9.8 12.2 L11.8 14.2" strokeWidth="1.45" />
          <path d="M10.9 13.1 L20.4 3.6" strokeWidth="1.25" strokeLinecap="round" />
        </svg>
      );
    case "book":
      return (
        <svg {...shared}>
          <path
            d="M5 4.5 H17.5 C18.6 4.5 19.5 5.4 19.5 6.5 V18 C19.5 18.8 18.8 19.5 18 19.5 H6.5 C5.4 19.5 4.5 18.6 4.5 17.5 V5 C4.5 4.7 4.7 4.5 5 4.5 Z"
            fill="currentColor"
            fillOpacity="0.10"
          />
          <path d="M7.5 4.5 V19.5" strokeOpacity="0.65" />
          <path d="M10.5 9 H16.5 M10.5 12 H15.5" strokeOpacity="0.72" />
          <path d="M14.5 19.5 V22.4 L16 21.2 L17.5 22.4 V19.5" stroke={accent} fill={accent} fillOpacity="0.28" />
          <circle cx="13.5" cy="6.8" r="1" fill={accent} stroke="none" />
        </svg>
      );
    case "astrolabe":
      return (
        <svg {...shared}>
          <circle cx="12" cy="12" r="7.5" strokeOpacity="0.82" />
          <ellipse cx="12" cy="12" rx="7.5" ry="3" transform="rotate(-28 12 12)" strokeOpacity="0.58" />
          <path d="M12 2.5 V4.5 M12 19.5 V21.5 M2.5 12 H4.5 M19.5 12 H21.5" strokeOpacity="0.7" />
          <path d="M13.6 9.2 A3.2 3.2 0 1 0 13.6 14.8 A2.4 2.4 0 1 1 13.6 9.2 Z" fill={accent} stroke="none" />
        </svg>
      );
    case "quill":
      return (
        <svg {...shared}>
          <path d="M19.5 4 C14.5 4.5 9.6 8.6 7.2 15.2 L5.2 19.5 L9.4 17.6 C15.2 15.2 19 10.2 19.5 4 Z" fill="currentColor" fillOpacity="0.14" />
          <path d="M7.2 15.2 L15 7.8" />
          <path d="M13 18.8 H19.5" stroke={accent} strokeOpacity="0.8" />
        </svg>
      );
    case "shield":
      return (
        <svg {...shared}>
          <path d="M12 3.4 L19 6.4 V11.8 C19 16.2 16 19.2 12 20.6 C8 19.2 5 16.2 5 11.8 V6.4 Z" fill="currentColor" fillOpacity="0.10" />
          <path d="M12 8.2 L13.1 10.9 L15.8 12 L13.1 13.1 L12 15.8 L10.9 13.1 L8.2 12 L10.9 10.9 Z" fill={accent} stroke="none" />
        </svg>
      );
    case "eye":
      return (
        <svg {...shared}>
          <path d="M2.5 12 C5.2 7.6 8.4 6 12 6 C15.6 6 18.8 7.6 21.5 12 C18.8 16.4 15.6 18 12 18 C8.4 18 5.2 16.4 2.5 12 Z" fill="currentColor" fillOpacity="0.08" />
          <circle cx="12" cy="12" r="3.1" />
          <circle cx="12" cy="12" r="1.2" fill={accent} stroke="none" />
        </svg>
      );
    case "mic":
      return (
        <svg {...shared}>
          <rect x="9.2" y="4.2" width="5.6" height="9.2" rx="2.8" fill="currentColor" fillOpacity="0.12" />
          <path d="M6.4 11.4 A5.6 5.6 0 0 0 17.6 11.4" />
          <path d="M12 17 V20.2 M9 20.2 H15" />
          <circle cx="12" cy="8.2" r="1" fill={accent} stroke="none" />
        </svg>
      );
    case "bell":
      return (
        <svg {...shared}>
          <path d="M18 15.5 C16.6 14 16.4 11.6 16.4 9.6 A4.4 4.4 0 0 0 7.6 9.6 C7.6 11.6 7.4 14 6 15.5 H18 Z" fill="currentColor" fillOpacity="0.12" />
          <path d="M10.2 18.2 A2 2 0 0 0 13.8 18.2" stroke={accent} />
          <circle cx="12" cy="4.4" r="1" fill={accent} stroke="none" />
        </svg>
      );
    case "compass":
    default:
      return (
        <svg {...shared}>
          <circle cx="12" cy="12" r="7.4" strokeDasharray="2.5 2.5" strokeOpacity="0.72" />
          <circle cx="12" cy="12" r="3" fill="currentColor" fillOpacity="0.12" />
          <path d="M12 2.6 V5.2 M12 18.8 V21.4 M2.6 12 H5.2 M18.8 12 H21.4" />
          <circle cx="12" cy="12" r="1.1" fill={accent} stroke="none" />
        </svg>
      );
  }
}

export function SettingsTabIcon({ tab, className = "h-4 w-4" }: { tab: SettingsTab; className?: string }) {
  switch (tab) {
    case "life":
      return <WitchGlyph kind="brooch" className={className} />;
    case "wardrobe":
      return <WitchGlyph kind="hat" className={className} />;
    case "memory":
      return <WitchGlyph kind="book" className={className} />;
    case "codex":
      return <WitchGlyph kind="quill" className={className} />;
    case "preferences":
      return <WitchGlyph kind="astrolabe" className={className} />;
    case "models":
      return <WitchGlyph kind="wand" className={className} />;
    case "system":
      return <WitchGlyph kind="compass" className={className} />;
    default:
      return null;
  }
}

export function AstrolabeCrestIcon({ className = "h-5 w-5" }: IconProps) {
  return (
    <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
      <circle cx="12" cy="12" r="9.2" stroke="#B08A4E" strokeWidth="1.15" strokeOpacity="0.72" />
      <circle cx="12" cy="12" r="6.2" stroke="#C5A265" strokeWidth="0.9" strokeOpacity="0.52" strokeDasharray="2 2" />
      <path d="M12 3.8 L13.7 10.3 L20.2 12 L13.7 13.7 L12 20.2 L10.3 13.7 L3.8 12 L10.3 10.3 Z" fill="#B08A4E" fillOpacity="0.88" />
      <circle cx="12" cy="12" r="1.6" fill="#38487E" />
    </svg>
  );
}

/** Standalone engraved Elaina 6-Point Star Brooch with crimson studs & 3 sapphire teardrop gems. */
export function CanonBroochEngraving({ className = "w-28 h-32" }: IconProps) {
  return (
    <svg viewBox="0 0 140 164" fill="none" className={className} aria-hidden="true">
      <circle cx="70" cy="66" r="52" stroke="#8C6E42" strokeWidth="1.25" />
      <circle cx="70" cy="66" r="46" stroke="#B08A4E" strokeWidth="0.8" strokeDasharray="2.5 3.5" />
      <polygon points="70,18 111,90 29,90" stroke="#7A5E38" strokeWidth="1.15" fill="#EFE7D6" fillOpacity="0.35" />
      <polygon points="70,114 29,42 111,42" stroke="#7A5E38" strokeWidth="1.15" fill="#EFE7D6" fillOpacity="0.35" />
      <circle cx="70" cy="66" r="13" stroke="#8C6E42" strokeWidth="1.1" fill="#FBF7EE" />
      <path d="M70 57 L72.4 63.6 L79 66 L72.4 68.4 L70 75 L67.6 68.4 L61 66 L67.6 63.6 Z" fill="#38487E" fillOpacity="0.65" />
      <circle cx="46" cy="24" r="2.2" fill="#9B4152" />
      <circle cx="94" cy="24" r="2.2" fill="#9B4152" />
      <circle cx="22" cy="66" r="2.2" fill="#9B4152" />
      <circle cx="118" cy="66" r="2.2" fill="#9B4152" />
      <path d="M48 122 C45 129 45 135 48 139 C51 135 51 129 48 122 Z" fill="#38487E" fillOpacity="0.72" />
      <path d="M70 126 C66 136 66 146 70 152 C74 146 74 136 70 126 Z" fill="#2E4278" fillOpacity="0.86" />
      <path d="M92 122 C89 129 89 135 92 139 C95 135 95 129 92 122 Z" fill="#38487E" fillOpacity="0.72" />
    </svg>
  );
}
