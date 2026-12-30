import React from "react";

export interface TheaterIconProps {
  className?: string;
  size?: number;
  filled?: boolean;
}

function buildSvgProps(
  { className, size }: TheaterIconProps,
  fill: "none" | "currentColor" = "none",
): React.SVGProps<SVGSVGElement> {
  return {
    viewBox: "0 0 24 24",
    fill,
    stroke: "currentColor",
    strokeWidth: 1.75,
    strokeLinecap: "round",
    strokeLinejoin: "round",
    "aria-hidden": true,
    width: size,
    height: size,
    className: className ?? (size ? "shrink-0" : "h-4 w-4 shrink-0"),
  };
}

export const XIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M18 6 6 18" />
    <path d="m6 6 12 12" />
  </svg>
);

export const ChevronDownIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="m6 9 6 6 6-6" />
  </svg>
);

export const ChevronRightIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="m9 18 6-6-6-6" />
  </svg>
);

export const ChevronLeftIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="m15 18-6-6 6-6" />
  </svg>
);

export const ChevronsLeftIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="m11 17-5-5 5-5" />
    <path d="m18 17-5-5 5-5" />
  </svg>
);

export const SearchIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <circle cx="11" cy="11" r="8" />
    <path d="m21 21-4.3-4.3" />
  </svg>
);

export const SlidersIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <line x1="21" x2="14" y1="4" y2="4" />
    <line x1="10" x2="3" y1="4" y2="4" />
    <line x1="21" x2="12" y1="12" y2="12" />
    <line x1="8" x2="3" y1="12" y2="12" />
    <line x1="21" x2="16" y1="20" y2="20" />
    <line x1="12" x2="3" y1="20" y2="20" />
    <line x1="14" x2="14" y1="2" y2="6" />
    <line x1="8" x2="8" y1="10" y2="14" />
    <line x1="16" x2="16" y1="18" y2="22" />
  </svg>
);

export const SettingsIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
    <circle cx="12" cy="12" r="3" />
  </svg>
);

export const MoreHorizontalIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <circle cx="12" cy="12" r="1" fill="currentColor" />
    <circle cx="19" cy="12" r="1" fill="currentColor" />
    <circle cx="5" cy="12" r="1" fill="currentColor" />
  </svg>
);

export const RefreshCwIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" />
    <path d="M21 3v5h-5" />
    <path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" />
    <path d="M8 16H3v5" />
  </svg>
);

export const ExternalLinkIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M15 3h6v6" />
    <path d="M10 14 21 3" />
    <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
  </svg>
);

export const Maximize2Icon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <polyline points="15 3 21 3 21 9" />
    <polyline points="9 21 3 21 3 15" />
    <line x1="21" x2="14" y1="3" y2="10" />
    <line x1="3" x2="10" y1="21" y2="14" />
  </svg>
);

export const CheckIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M20 6 9 17l-5-5" />
  </svg>
);

export const BookmarkIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props, props.filled ? "currentColor" : "none")}>
    <path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z" />
  </svg>
);

export const PlusIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M5 12h14" />
    <path d="M12 5v14" />
  </svg>
);

export const UploadIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
    <polyline points="17 8 12 3 7 8" />
    <line x1="12" x2="12" y1="3" y2="15" />
  </svg>
);

export const DownloadIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
    <polyline points="7 10 12 15 17 10" />
    <line x1="12" x2="12" y1="15" y2="3" />
  </svg>
);

export const PencilIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z" />
    <path d="m15 5 4 4" />
  </svg>
);

export const Trash2Icon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M3 6h18" />
    <path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6" />
    <path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2" />
    <line x1="10" x2="10" y1="11" y2="17" />
    <line x1="14" x2="14" y1="11" y2="17" />
  </svg>
);

export const ImageIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <rect width="18" height="18" x="3" y="3" rx="2" ry="2" />
    <circle cx="9" cy="9" r="2" />
    <path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21" />
  </svg>
);

export const MicIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z" />
    <path d="M19 10v2a7 7 0 0 1-14 0v-2" />
    <line x1="12" x2="12" y1="19" y2="22" />
  </svg>
);

export const BookOpenIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z" />
    <path d="M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z" />
  </svg>
);

export const FileTextIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" />
    <path d="M14 2v4a2 2 0 0 0 2 2h4" />
    <path d="M10 9H8" />
    <path d="M16 13H8" />
    <path d="M16 17H8" />
  </svg>
);

export const GridIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <rect width="7" height="7" x="3" y="3" rx="1" />
    <rect width="7" height="7" x="14" y="3" rx="1" />
    <rect width="7" height="7" x="14" y="14" rx="1" />
    <rect width="7" height="7" x="3" y="14" rx="1" />
  </svg>
);

export const ListIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <line x1="8" x2="21" y1="6" y2="6" />
    <line x1="8" x2="21" y1="12" y2="12" />
    <line x1="8" x2="21" y1="18" y2="18" />
    <line x1="3" x2="3.01" y1="6" y2="6" />
    <line x1="3" x2="3.01" y1="12" y2="12" />
    <line x1="3" x2="3.01" y1="18" y2="18" />
  </svg>
);

export const SparklesIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="m12 3-1.912 5.813a2 2 0 0 1-1.275 1.275L3 12l5.813 1.912a2 2 0 0 1 1.275 1.275L12 21l1.912-5.813a2 2 0 0 1 1.275-1.275L21 12l-5.813-1.912a2 2 0 0 1-1.275-1.275L12 3Z" />
    <path d="M5 3v4" />
    <path d="M19 17v4" />
    <path d="M3 5h4" />
    <path d="M17 19h4" />
  </svg>
);

export const MusicIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M9 18V5l12-2v13" />
    <circle cx="6" cy="18" r="3" />
    <circle cx="18" cy="16" r="3" />
  </svg>
);

export const DiceIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <rect width="18" height="18" x="3" y="3" rx="2" ry="2" />
    <path d="M16 8h.01" />
    <path d="M8 8h.01" />
    <path d="M8 16h.01" />
    <path d="M16 16h.01" />
    <path d="M12 12h.01" />
  </svg>
);

export const ClockIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <circle cx="12" cy="12" r="9" />
    <polyline points="12 7 12 12 15.5 14" />
  </svg>
);

export const MapPinIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M20 10c0 5-8 11-8 11s-8-6-8-11a8 8 0 0 1 16 0Z" />
    <circle cx="12" cy="10" r="3" />
  </svg>
);

export const CloudIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z" />
  </svg>
);

export const ShirtIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M20.38 3.46 16 2a4 4 0 0 1-8 0L3.62 3.46a2 2 0 0 0-1.34 2.23l.58 3.47a1 1 0 0 0 .99.84H6v10c0 1.1.9 2 2 2h8a2 2 0 0 0 2-2V10h2.15a1 1 0 0 0 .99-.84l.58-3.47a2 2 0 0 0-1.34-2.23Z" />
  </svg>
);

export const HeartPulseIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z" />
    <path d="M3.22 12H9.5l1.5-3 2 6 1.5-3h6.28" />
  </svg>
);

export const BackpackIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M4 10a4 4 0 0 1 4-4h8a4 4 0 0 1 4 4v10a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z" />
    <path d="M9 6V4a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2" />
    <path d="M8 21v-5a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v5" />
    <path d="M8 10h8" />
    <path d="M9 18h6" />
  </svg>
);

export const MapIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <polygon points="3 6 9 3 15 6 21 3 21 18 15 21 9 18 3 21" />
    <line x1="9" x2="9" y1="3" y2="18" />
    <line x1="15" x2="15" y1="6" y2="21" />
  </svg>
);

export const UsersIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
    <circle cx="9" cy="7" r="4" />
    <path d="M22 21v-2a4 4 0 0 0-3-3.87" />
    <path d="M16 3.13a4 4 0 0 1 0 7.75" />
  </svg>
);

export const LinkIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
    <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
  </svg>
);

export const HomeIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="m3 9 9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
    <polyline points="9 22 9 12 15 12 15 22" />
  </svg>
);

export const CompassIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <circle cx="12" cy="12" r="9" />
    <polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76" />
  </svg>
);

export const ScrollTextIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M8 21h12a2 2 0 0 0 2-2v-2H10v2a2 2 0 1 1-4 0V5a2 2 0 1 0-4 0v3h4" />
    <path d="M19 17V5a2 2 0 0 0-2-2H4" />
    <path d="M15 8h-5" />
    <path d="M15 12h-5" />
  </svg>
);

export const EditIcon: React.FC<TheaterIconProps> = (props) => (
  <svg {...buildSvgProps(props)}>
    <path d="M12 20h9" />
    <path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z" />
  </svg>
);

export const SyncArrowsIcon: React.FC<{ className?: string; spinning?: boolean }> = ({
  className = "h-3.5 w-3.5",
  spinning = false,
}) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={`${className} ${spinning ? "animate-spin" : ""}`}
  >
    <path d="M13 6.25A5.25 5.25 0 0 0 3.9 4.5" />
    <polyline points="13 3.25 13 6.25 10 6.25" />
    <path d="M3 9.75A5.25 5.25 0 0 0 12.1 11.5" />
    <polyline points="3 12.75 3 9.75 6 9.75" />
  </svg>
);

/**
 * Bespoke 1.5px stroke 3-bar linear waveform SVG.
 * Gently animates bar heights when `active` is true.
 */
export const ReaderWaveformIcon: React.FC<{
  active?: boolean;
  className?: string;
}> = ({ active = false, className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={`${className} ${active ? "theater-reader-wave-active" : ""}`}
  >
    <line className="theater-wave-bar-1" x1="3.5" y1="5.5" x2="3.5" y2="10.5" />
    <line className="theater-wave-bar-2" x1="8" y1="2.75" x2="8" y2="13.25" />
    <line className="theater-wave-bar-3" x1="12.5" y1="4.75" x2="12.5" y2="11.25" />
  </svg>
);
