import React, { useEffect, useMemo, useState } from "react";
import type {
  TheaterAwarenessLevel,
  TheaterCommitmentStatus,
  TheaterNarrativePerspectiveMode,
  TheaterUniversalCharacterState,
  TheaterUniversalCommitment,
  TheaterUniversalLocationNode,
  TheaterUniversalResolvedTheme,
  TheaterUniversalStatusConfig,
  TheaterUniversalTheme,
  TheaterUniversalWorldState,
} from "../../../Service/theaterApi";
import {
  BackpackIcon,
  BookmarkIcon,
  CheckIcon,
  ChevronDownIcon,
  ClockIcon,
  CloudIcon,
  CompassIcon,
  EditIcon,
  HeartPulseIcon,
  HomeIcon,
  LinkIcon,
  MapIcon,
  MapPinIcon,
  PlusIcon,
  RefreshCwIcon,
  ScrollTextIcon,
  ShirtIcon,
  SparklesIcon,
  Trash2Icon,
  UsersIcon,
  XIcon,
} from "../TheaterIcons";
const TheaterUniversalMap = React.lazy(() =>
  import("./TheaterUniversalMap").then((m) => ({ default: m.TheaterUniversalMap })),
);

export interface TheaterUniversalStatusBarHostProps {
  config: TheaterUniversalStatusConfig;
  resolvedTheme: TheaterUniversalResolvedTheme;
  worldState: TheaterUniversalWorldState | null;
  running: boolean;
  saving: boolean;
  onRefreshNow: () => void;
  onChangeTheme: (theme: TheaterUniversalTheme) => void;
  onChangePerspectiveMode?: (mode: TheaterNarrativePerspectiveMode) => void;
  onSaveWorldState: (nextState: TheaterUniversalWorldState) => void;
  onToggleEnabled?: (enabled: boolean) => void;
}

export interface TheaterUniversalStatusBarProps extends TheaterUniversalStatusBarHostProps {
  isDarkSurface?: boolean;
  isModernSurface?: boolean;
  className?: string;
}

type UniversalTabId = "characters" | "scene" | "relations" | "commitments" | "map";

interface ThemeSkin {
  shell: string;
  stripHover: string;
  divider: string;
  accentText: string;
  mutedText: string;
  subtleCard: string;
  tabBar: string;
  tabActive: string;
  tabInactive: string;
  pillActive: string;
  pillInactive: string;
  badge: string;
  chip: string;
  actionBtn: string;
  inputClass: string;
  barTrack: string;
  barAffinity: string;
  barTrust: string;
  barTension: string;
  themeLabel: string;
}

function getThemeSkin(
  theme: TheaterUniversalResolvedTheme,
  isDark: boolean,
  isModernSurface: boolean,
): ThemeSkin {
  if (theme === "xianxia") {
    return isDark
      ? {
          shell:
            "border-[#D4AF37]/30 bg-[#1A1612]/90 text-[#F4EAD5] shadow-[0_8px_24px_rgba(0,0,0,0.34)] ring-1 ring-inset ring-[#C44536]/15",
          stripHover: "hover:bg-[#D4AF37]/[0.06]",
          divider: "border-[#D4AF37]/20",
          accentText: "text-[#E6C567]",
          mutedText: "text-[#B8A78B]",
          subtleCard: "border-[#D4AF37]/20 bg-[#221C16]/85",
          tabBar: "bg-[#15110E]/80 border-[#D4AF37]/20",
          tabActive:
            "border-[#C44536]/55 bg-[#C44536]/20 text-[#F8D8CF] shadow-sm",
          tabInactive:
            "border-transparent text-[#B8A78B] hover:text-[#F4EAD5] hover:bg-[#D4AF37]/10",
          pillActive: "border-[#D4AF37]/55 bg-[#D4AF37]/18 text-[#F5DFA0]",
          pillInactive:
            "border-[#D4AF37]/20 bg-[#211B15] text-[#B8A78B] hover:border-[#D4AF37]/40 hover:text-[#F4EAD5]",
          badge: "border-[#C44536]/40 bg-[#C44536]/18 text-[#F5C5B8]",
          chip: "border-[#D4AF37]/25 bg-[#D4AF37]/10 text-[#EAD499]",
          actionBtn:
            "border-[#D4AF37]/30 bg-[#251E17] text-[#F1E1BE] hover:border-[#D4AF37]/60 hover:bg-[#2F261D]",
          inputClass:
            "border-[#D4AF37]/30 bg-[#15110E] text-[#F4EAD5] placeholder:text-[#8E7D64] focus:border-[#D4AF37]/70",
          barTrack: "bg-[#D4AF37]/15",
          barAffinity: "bg-[#C44536]",
          barTrust: "bg-[#D4AF37]",
          barTension: "bg-[#B96D3B]",
          themeLabel: "古风",
        }
      : {
          shell:
            "border-[#8C6B32]/35 bg-[#FBF6EA]/95 text-[#2E2219] shadow-[0_6px_20px_rgba(88,63,31,0.08)] ring-1 ring-inset ring-[#8E3535]/10",
          stripHover: "hover:bg-[#8C6B32]/[0.06]",
          divider: "border-[#8C6B32]/22",
          accentText: "text-[#8E3535]",
          mutedText: "text-[#756047]",
          subtleCard: "border-[#8C6B32]/22 bg-[#F6EFE0]/85",
          tabBar: "bg-[#F3EBD8]/85 border-[#8C6B32]/20",
          tabActive:
            "border-[#8E3535]/45 bg-[#8E3535]/12 text-[#7B2828] font-medium",
          tabInactive:
            "border-transparent text-[#6E5940] hover:text-[#2E2219] hover:bg-[#8C6B32]/10",
          pillActive: "border-[#8E3535]/45 bg-[#8E3535]/12 text-[#7B2828] font-medium",
          pillInactive:
            "border-[#8C6B32]/25 bg-[#F7F0E2] text-[#6E5940] hover:border-[#8C6B32]/50 hover:text-[#2E2219]",
          badge: "border-[#8E3535]/35 bg-[#8E3535]/10 text-[#7B2828]",
          chip: "border-[#8C6B32]/30 bg-[#8C6B32]/10 text-[#6B4E20]",
          actionBtn:
            "border-[#8C6B32]/35 bg-[#F6EFE0] text-[#4C3926] hover:border-[#8E3535]/50 hover:text-[#2E2219]",
          inputClass:
            "border-[#8C6B32]/35 bg-white/90 text-[#2E2219] placeholder:text-[#9A8469] focus:border-[#8E3535]/60",
          barTrack: "bg-[#8C6B32]/16",
          barAffinity: "bg-[#8E3535]",
          barTrust: "bg-[#8C6B32]",
          barTension: "bg-[#B85D3B]",
          themeLabel: "古风",
        };
  }

  if (theme === "fantasy") {
    return isDark
      ? {
          shell:
            "border-[#C5A265]/32 bg-[#171324]/92 text-[#EFEAF8] shadow-[0_8px_24px_rgba(8,6,20,0.42)] ring-1 ring-inset ring-[#A78BFA]/15",
          stripHover: "hover:bg-[#A78BFA]/[0.07]",
          divider: "border-[#C5A265]/22",
          accentText: "text-[#D7B67A]",
          mutedText: "text-[#ABA1C5]",
          subtleCard: "border-[#C5A265]/22 bg-[#201A33]/85",
          tabBar: "bg-[#13101F]/80 border-[#C5A265]/20",
          tabActive:
            "border-[#A78BFA]/50 bg-[#A78BFA]/18 text-[#EDE9FE] shadow-sm",
          tabInactive:
            "border-transparent text-[#ABA1C5] hover:text-white hover:bg-[#A78BFA]/10",
          pillActive: "border-[#C5A265]/55 bg-[#C5A265]/18 text-[#F6E2B8]",
          pillInactive:
            "border-[#C5A265]/22 bg-[#211B33] text-[#ABA1C5] hover:border-[#C5A265]/45 hover:text-white",
          badge: "border-[#A78BFA]/40 bg-[#A78BFA]/18 text-[#DDD6FE]",
          chip: "border-[#C5A265]/28 bg-[#C5A265]/12 text-[#ECD4A3]",
          actionBtn:
            "border-[#C5A265]/32 bg-[#221C35] text-[#EAE2F8] hover:border-[#C5A265]/60 hover:bg-[#2B2342]",
          inputClass:
            "border-[#C5A265]/32 bg-[#13101F] text-[#EFEAF8] placeholder:text-[#7E739B] focus:border-[#A78BFA]/70",
          barTrack: "bg-[#A78BFA]/15",
          barAffinity: "bg-[#C084FC]",
          barTrust: "bg-[#C5A265]",
          barTension: "bg-[#F472B6]",
          themeLabel: "西幻",
        }
      : {
          shell:
            "border-[#9A7432]/32 bg-[#FAF7FD]/95 text-[#261E34] shadow-[0_6px_20px_rgba(69,46,105,0.08)] ring-1 ring-inset ring-[#6D4C9A]/10",
          stripHover: "hover:bg-[#6D4C9A]/[0.05]",
          divider: "border-[#9A7432]/20",
          accentText: "text-[#6D4C9A]",
          mutedText: "text-[#6A5C7F]",
          subtleCard: "border-[#9A7432]/22 bg-[#F4EFFA]/85",
          tabBar: "bg-[#F1EAF9]/85 border-[#9A7432]/20",
          tabActive:
            "border-[#6D4C9A]/45 bg-[#6D4C9A]/12 text-[#5B3B87] font-medium",
          tabInactive:
            "border-transparent text-[#6A5C7F] hover:text-[#261E34] hover:bg-[#6D4C9A]/10",
          pillActive: "border-[#6D4C9A]/45 bg-[#6D4C9A]/12 text-[#5B3B87] font-medium",
          pillInactive:
            "border-[#9A7432]/25 bg-[#F5F0FA] text-[#6A5C7F] hover:border-[#6D4C9A]/45 hover:text-[#261E34]",
          badge: "border-[#6D4C9A]/35 bg-[#6D4C9A]/10 text-[#5B3B87]",
          chip: "border-[#9A7432]/30 bg-[#9A7432]/10 text-[#7C5B21]",
          actionBtn:
            "border-[#9A7432]/35 bg-[#F5F0FA] text-[#45355D] hover:border-[#6D4C9A]/50 hover:text-[#261E34]",
          inputClass:
            "border-[#9A7432]/35 bg-white/95 text-[#261E34] placeholder:text-[#9283AA] focus:border-[#6D4C9A]/60",
          barTrack: "bg-[#6D4C9A]/14",
          barAffinity: "bg-[#7C3AED]",
          barTrust: "bg-[#9A7432]",
          barTension: "bg-[#DB2777]",
          themeLabel: "西幻",
        };
  }

  // modern
  return isDark
    ? {
        shell:
          "border-slate-700/75 bg-slate-900/85 text-slate-100 backdrop-blur-md shadow-[0_8px_24px_rgba(2,6,23,0.38)]",
        stripHover: "hover:bg-sky-400/[0.06]",
        divider: "border-slate-700/70",
        accentText: "text-[#60A5FA]",
        mutedText: "text-slate-400",
        subtleCard: "border-slate-700/70 bg-slate-800/65",
        tabBar: "bg-slate-950/60 border-slate-700/70",
        tabActive: "border-[#60A5FA]/50 bg-[#60A5FA]/15 text-sky-100 shadow-sm",
        tabInactive:
          "border-transparent text-slate-400 hover:text-slate-100 hover:bg-slate-800/70",
        pillActive: "border-[#60A5FA]/50 bg-[#60A5FA]/16 text-sky-100",
        pillInactive:
          "border-slate-700/80 bg-slate-800/70 text-slate-400 hover:border-slate-500 hover:text-slate-100",
        badge: "border-[#60A5FA]/35 bg-[#60A5FA]/15 text-sky-200",
        chip: "border-slate-600/70 bg-slate-800/90 text-slate-200",
        actionBtn:
          "border-slate-700 bg-slate-800/90 text-slate-200 hover:border-[#60A5FA]/55 hover:text-white",
        inputClass:
          "border-slate-700 bg-slate-950/90 text-slate-100 placeholder:text-slate-500 focus:border-[#60A5FA]",
        barTrack: "bg-slate-700/70",
        barAffinity: "bg-sky-400",
        barTrust: "bg-emerald-400",
        barTension: "bg-amber-400",
        themeLabel: "都市",
      }
    : {
        shell: isModernSurface
          ? "border-slate-200/95 bg-white/88 text-slate-900 backdrop-blur-md shadow-[0_6px_20px_rgba(15,23,42,0.06)]"
          : "border-[#D8D0C2] bg-[#FAF9F6]/94 text-slate-900 shadow-[0_6px_18px_rgba(15,23,42,0.05)]",
        stripHover: "hover:bg-blue-600/[0.04]",
        divider: "border-slate-200/85",
        accentText: "text-[#2563EB]",
        mutedText: "text-slate-500",
        subtleCard: "border-slate-200/85 bg-slate-50/85",
        tabBar: "bg-slate-100/80 border-slate-200/80",
        tabActive: "border-[#2563EB]/40 bg-white text-[#1D4ED8] font-medium shadow-xs",
        tabInactive:
          "border-transparent text-slate-600 hover:text-slate-900 hover:bg-white/70",
        pillActive: "border-[#2563EB]/45 bg-[#2563EB]/10 text-[#1D4ED8] font-medium",
        pillInactive:
          "border-slate-200/90 bg-white/80 text-slate-600 hover:border-blue-400/50 hover:text-slate-900",
        badge: "border-[#2563EB]/30 bg-[#2563EB]/10 text-[#1D4ED8]",
        chip: "border-slate-200/90 bg-white text-slate-700",
        actionBtn:
          "border-slate-200/95 bg-white text-slate-700 hover:border-[#2563EB]/45 hover:text-slate-950",
        inputClass:
          "border-slate-300 bg-white text-slate-900 placeholder:text-slate-400 focus:border-[#2563EB]",
        barTrack: "bg-slate-200",
        barAffinity: "bg-[#2563EB]",
        barTrust: "bg-emerald-600",
        barTension: "bg-amber-500",
        themeLabel: "都市",
      };
}

const THEME_OPTIONS: Array<{ value: TheaterUniversalResolvedTheme; label: string }> = [
  { value: "modern", label: "都市" },
  { value: "xianxia", label: "古风" },
  { value: "fantasy", label: "西幻" },
];

const PERSPECTIVE_OPTIONS: Array<{
  value: TheaterNarrativePerspectiveMode;
  label: string;
  hint: string;
}> = [
  {
    value: "omniscient",
    label: "全知",
    hint: "全知视角：状态投影包含全部已知线索与多场次动态",
  },
  {
    value: "restricted_present",
    label: "在场视角",
    hint: "在场视角：按认知盲区收敛离场/未告知线索，防止跨场剧透",
  },
];

const COMMITMENT_STATUS_TRANSITIONS: Array<{
  value: TheaterCommitmentStatus;
  label: string;
}> = [
  { value: "active", label: "进行中" },
  { value: "fulfilled", label: "已履约" },
  { value: "postponed", label: "已延期" },
  { value: "cancelled", label: "已取消" },
];

function getCommitmentStatusMeta(
  status: TheaterCommitmentStatus,
  isDark: boolean,
): { label: string; badgeClass: string } {
  switch (status) {
    case "active":
      return {
        label: "进行中",
        badgeClass: isDark
          ? "border-emerald-400/40 bg-emerald-500/15 text-emerald-200"
          : "border-emerald-600/35 bg-emerald-600/10 text-emerald-800",
      };
    case "fulfilled":
      return {
        label: "已履约",
        badgeClass: isDark
          ? "border-sky-400/40 bg-sky-500/15 text-sky-200"
          : "border-sky-600/35 bg-sky-600/10 text-sky-800",
      };
    case "postponed":
      return {
        label: "已延期",
        badgeClass: isDark
          ? "border-amber-400/40 bg-amber-500/15 text-amber-200"
          : "border-amber-600/35 bg-amber-600/10 text-amber-800",
      };
    case "broken":
      return {
        label: "已违约",
        badgeClass: isDark
          ? "border-rose-400/40 bg-rose-500/15 text-rose-200"
          : "border-rose-600/35 bg-rose-600/10 text-rose-800",
      };
    case "cancelled":
    default:
      return {
        label: "已取消",
        badgeClass: isDark
          ? "border-slate-500/40 bg-slate-500/15 text-slate-300"
          : "border-slate-400/45 bg-slate-500/10 text-slate-600",
      };
  }
}

function getEpistemicLevelMeta(
  level: TheaterAwarenessLevel,
  isDark: boolean,
): { label: string; chipClass: string } {
  switch (level) {
    case "known":
      return {
        label: "已知",
        chipClass: isDark
          ? "border-emerald-400/35 bg-emerald-500/14 text-emerald-200"
          : "border-emerald-600/30 bg-emerald-600/10 text-emerald-800",
      };
    case "partially_informed":
      return {
        label: "半知",
        chipClass: isDark
          ? "border-amber-400/35 bg-amber-500/14 text-amber-200"
          : "border-amber-600/30 bg-amber-600/10 text-amber-800",
      };
    case "misled":
      return {
        label: "误判",
        chipClass: isDark
          ? "border-rose-400/35 bg-rose-500/14 text-rose-200"
          : "border-rose-600/30 bg-rose-600/10 text-rose-800",
      };
    case "unaware":
    default:
      return {
        label: "不知情",
        chipClass: isDark
          ? "border-slate-500/40 bg-slate-500/15 text-slate-300"
          : "border-slate-400/40 bg-slate-500/10 text-slate-600",
      };
  }
}

function isCommitmentActiveGroup(status: TheaterCommitmentStatus): boolean {
  return status === "active" || status === "postponed";
}

function createEmptyWorldState(): TheaterUniversalWorldState {
  return {
    scene: {
      timeLabel: "",
      weatherLabel: "",
      atmosphere: "",
      currentLocationId: "",
      currentLocationName: "",
      recentEvents: [],
    },
    characters: [],
    relationships: [],
    locations: [],
    commitments: [],
  };
}

function clampPercent(val: number): number {
  return Math.max(0, Math.min(100, Math.round(val)));
}

function formatMetricBarWidth(val: number): number {
  // Support both 0..100 and -100..100 ranges cleanly.
  if (val < 0) return clampPercent((val + 100) / 2);
  return clampPercent(val);
}

interface CharacterEditDraft {
  mood: string;
  outfitOuter: string;
  outfitInner: string;
  outfitAccessories: string;
  outfitCondition: string;
  bodyPosture: string;
  bodyCondition: string;
}

export const TheaterUniversalStatusBar: React.FC<TheaterUniversalStatusBarProps> = ({
  config,
  resolvedTheme,
  worldState,
  running,
  saving,
  onRefreshNow,
  onChangeTheme,
  onChangePerspectiveMode,
  onSaveWorldState,
  isDarkSurface = false,
  isModernSurface = false,
  className = "",
}) => {
  const skin = useMemo(
    () => getThemeSkin(resolvedTheme, isDarkSurface, isModernSurface),
    [resolvedTheme, isDarkSurface, isModernSurface],
  );

  const [expanded, setExpanded] = useState(false);
  const [activeTab, setActiveTab] = useState<UniversalTabId>("characters");
  const [selectedCharId, setSelectedCharId] = useState<string | null>(null);
  const [editingChar, setEditingChar] = useState(false);
  const [charDraft, setCharDraft] = useState<CharacterEditDraft | null>(null);
  const [newDetailText, setNewDetailText] = useState("");
  const [addingDetail, setAddingDetail] = useState(false);
  const [expandedEpistemicIds, setExpandedEpistemicIds] = useState<Record<string, boolean>>({});
  const [showClosedCommitments, setShowClosedCommitments] = useState(false);

  const perspectiveMode: TheaterNarrativePerspectiveMode =
    config.perspectiveMode ?? "omniscient";

  const characters = worldState?.characters ?? [];
  const relationships = worldState?.relationships ?? [];
  const locations = worldState?.locations ?? [];
  const commitments = worldState?.commitments ?? [];
  const scene = worldState?.scene;

  const activeCommitments = useMemo(
    () => commitments.filter((c) => isCommitmentActiveGroup(c.status)),
    [commitments],
  );
  const closedCommitments = useMemo(
    () => commitments.filter((c) => !isCommitmentActiveGroup(c.status)),
    [commitments],
  );

  const hasContent = Boolean(
    scene?.timeLabel?.trim() ||
      scene?.currentLocationName?.trim() ||
      characters.length > 0 ||
      locations.length > 0 ||
      relationships.length > 0 ||
      commitments.length > 0 ||
      (scene?.recentEvents?.length ?? 0) > 0,
  );

  // Reset inline edit drafts whenever the viewed worldState node/snapshot switches
  // so flipping pages never overwrites the new node with a previous node's draft.
  const worldStateIsNull = worldState === null;
  useEffect(() => {
    setEditingChar(false);
    setCharDraft(null);
    setAddingDetail(false);
    setNewDetailText("");
    setExpandedEpistemicIds({});
  }, [worldState?.lastAnalyzedNodeId, worldState?.lastUpdatedAt, worldStateIsNull]);

  const presentCount = useMemo(
    () => characters.filter((c) => c.present).length,
    [characters],
  );
  const visitedLocationCount = useMemo(
    () => locations.filter((l) => l.visited).length,
    [locations],
  );

  const sortedCharacters = useMemo(() => {
    return [...characters].sort((a, b) => Number(b.present) - Number(a.present));
  }, [characters]);

  // Keep selected character valid
  useEffect(() => {
    if (sortedCharacters.length === 0) {
      setSelectedCharId(null);
      setEditingChar(false);
      setCharDraft(null);
      return;
    }
    if (!selectedCharId || !sortedCharacters.some((c) => (c.id || c.name) === selectedCharId)) {
      setSelectedCharId(sortedCharacters[0].id || sortedCharacters[0].name);
      setEditingChar(false);
      setCharDraft(null);
    }
  }, [sortedCharacters, selectedCharId]);

  const selectedCharacter: TheaterUniversalCharacterState | null = useMemo(() => {
    if (!selectedCharId) return sortedCharacters[0] ?? null;
    return (
      sortedCharacters.find((c) => (c.id || c.name) === selectedCharId) ??
      sortedCharacters[0] ??
      null
    );
  }, [sortedCharacters, selectedCharId]);

  const locationById = useMemo(
    () => new Map(locations.map((l) => [l.id, l])),
    [locations],
  );

  const currentLocationNode: TheaterUniversalLocationNode | null = useMemo(() => {
    if (scene?.currentLocationId && locationById.has(scene.currentLocationId)) {
      return locationById.get(scene.currentLocationId) ?? null;
    }
    const name = scene?.currentLocationName?.trim();
    if (name) {
      return locations.find((l) => l.name.trim() === name) ?? null;
    }
    return locations[0] ?? null;
  }, [scene, locationById, locations]);

  const currentLocationParent = useMemo(() => {
    if (!currentLocationNode?.parentId) return null;
    return locationById.get(currentLocationNode.parentId) ?? null;
  }, [currentLocationNode, locationById]);

  const ThemeEmblemIcon =
    resolvedTheme === "xianxia"
      ? ScrollTextIcon
      : resolvedTheme === "fantasy"
        ? SparklesIcon
        : CompassIcon;

  const beginEditCharacter = (ch: TheaterUniversalCharacterState) => {
    setCharDraft({
      mood: ch.mood ?? "",
      outfitOuter: ch.outfitOuter ?? "",
      outfitInner: ch.outfitInner ?? "",
      outfitAccessories: ch.outfitAccessories ?? "",
      outfitCondition: ch.outfitCondition ?? "",
      bodyPosture: ch.bodyPosture ?? "",
      bodyCondition: ch.bodyCondition ?? "",
    });
    setEditingChar(true);
  };

  const commitCharacterEdit = () => {
    if (!selectedCharacter || !charDraft) return;
    const base = worldState ?? createEmptyWorldState();
    const targetKey = selectedCharacter.id || selectedCharacter.name;
    const nextCharacters = base.characters.map((ch) =>
      (ch.id || ch.name) === targetKey
        ? {
            ...ch,
            mood: charDraft.mood.trim(),
            outfitOuter: charDraft.outfitOuter.trim(),
            outfitInner: charDraft.outfitInner.trim(),
            outfitAccessories: charDraft.outfitAccessories.trim(),
            outfitCondition: charDraft.outfitCondition.trim(),
            bodyPosture: charDraft.bodyPosture.trim(),
            bodyCondition: charDraft.bodyCondition.trim(),
          }
        : ch,
    );
    onSaveWorldState({
      ...base,
      characters: nextCharacters,
    });
    setEditingChar(false);
    setCharDraft(null);
  };

  const handleAddLocationDetail = () => {
    const trimmed = newDetailText.trim();
    if (!trimmed) return;
    const base = worldState ?? createEmptyWorldState();
    let nextLocations: TheaterUniversalLocationNode[];
    if (currentLocationNode) {
      nextLocations = base.locations.map((loc) =>
        loc.id === currentLocationNode.id
          ? {
              ...loc,
              persistentDetails: [...(loc.persistentDetails ?? []), trimmed],
            }
          : loc,
      );
    } else {
      const locName = scene?.currentLocationName?.trim() || "当前场景";
      const locId = scene?.currentLocationId?.trim() || "loc_current";
      nextLocations = [
        ...base.locations,
        {
          id: locId,
          name: locName,
          parentId: null,
          kind: "room",
          connectedTo: [],
          persistentDesc: scene?.atmosphere ?? "",
          persistentDetails: [trimmed],
          visited: true,
        },
      ];
    }
    onSaveWorldState({
      ...base,
      locations: nextLocations,
    });
    setNewDetailText("");
    setAddingDetail(false);
  };

  const handleDeleteLocationDetail = (detailIndex: number) => {
    if (!worldState || !currentLocationNode) return;
    const nextLocations = worldState.locations.map((loc) =>
      loc.id === currentLocationNode.id
        ? {
            ...loc,
            persistentDetails: (loc.persistentDetails ?? []).filter((_, idx) => idx !== detailIndex),
          }
        : loc,
    );
    onSaveWorldState({
      ...worldState,
      locations: nextLocations,
    });
  };

  const handleUpdateCommitmentStatus = (
    commitmentId: string,
    nextStatus: TheaterCommitmentStatus,
  ) => {
    if (!worldState || saving) return;
    const currentList = worldState.commitments ?? [];
    const target = currentList.find((c) => c.id === commitmentId);
    if (!target || target.status === nextStatus) return;
    const nextCommitments = currentList.map((c) =>
      c.id === commitmentId ? { ...c, status: nextStatus } : c,
    );
    onSaveWorldState({
      ...worldState,
      commitments: nextCommitments,
    });
  };

  const toggleCommitmentEpistemic = (commitmentId: string) => {
    setExpandedEpistemicIds((prev) => ({
      ...prev,
      [commitmentId]: !prev[commitmentId],
    }));
  };

  const renderCommitmentCard = (item: TheaterUniversalCommitment, idx: number) => {
    const key = item.id || `commit-${idx}`;
    const statusMeta = getCommitmentStatusMeta(item.status, isDarkSurface);
    const epistemicList = item.epistemic ?? [];
    const epistemicOpen = Boolean(expandedEpistemicIds[key]);

    return (
      <div
        key={key}
        data-testid={`universal-commitment-${key}`}
        className={`rounded-xl border p-3 ${skin.subtleCard}`}
      >
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-[13px] font-semibold leading-snug">{item.title}</span>
              <span
                className={`rounded-full border px-2 py-0.5 text-[10.5px] font-medium ${statusMeta.badgeClass}`}
              >
                {statusMeta.label}
              </span>
              {item.deadline?.trim() && (
                <span
                  className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[10.5px] ${skin.chip}`}
                >
                  <ClockIcon className="h-3 w-3" />
                  <span>{item.deadline}</span>
                </span>
              )}
            </div>

            {item.parties && item.parties.length > 0 && (
              <div className="mt-1.5 flex flex-wrap items-center gap-1">
                {item.parties.map((party, pIdx) => (
                  <span
                    key={`${key}-party-${pIdx}`}
                    className={`rounded border px-1.5 py-0.5 text-[10.5px] ${skin.chip}`}
                  >
                    {party}
                  </span>
                ))}
              </div>
            )}
          </div>

          {/* One-click status transition pills */}
          <div
            className="flex shrink-0 flex-wrap items-center gap-1"
            role="group"
            aria-label={`切换约定状态：${item.title}`}
          >
            {COMMITMENT_STATUS_TRANSITIONS.map((opt) => {
              const isCurrent = item.status === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  disabled={saving || isCurrent}
                  onClick={() => handleUpdateCommitmentStatus(item.id, opt.value)}
                  className={`cursor-pointer rounded-md border px-1.5 py-0.5 text-[11px] transition-colors disabled:cursor-default ${
                    isCurrent
                      ? skin.pillActive
                      : `${skin.pillInactive} disabled:opacity-50`
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
        </div>

        {item.detail?.trim() && (
          <p className="mt-2 font-serif text-[12.5px] leading-snug opacity-90">
            {item.detail}
          </p>
        )}

        {item.statusNote?.trim() && (
          <p className={`mt-1 text-[11.5px] ${skin.mutedText}`}>备注：{item.statusNote}</p>
        )}

        {/* Collapsible per-actor epistemic chips */}
        {epistemicList.length > 0 && (
          <div className={`mt-2.5 border-t pt-2 ${skin.divider}`}>
            <button
              type="button"
              aria-expanded={epistemicOpen}
              onClick={() => toggleCommitmentEpistemic(key)}
              className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-md px-1 py-0.5 text-left text-[11.5px] transition-colors ${skin.stripHover}`}
            >
              <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                <span className={`shrink-0 font-medium ${skin.mutedText}`}>
                  认知视角 ({epistemicList.length})
                </span>
                {!epistemicOpen &&
                  epistemicList.slice(0, 4).map((ev, eIdx) => {
                    const meta = getEpistemicLevelMeta(ev.level, isDarkSurface);
                    return (
                      <span
                        key={`${key}-ep-preview-${eIdx}`}
                        className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[10.5px] ${meta.chipClass}`}
                      >
                        <span>{ev.actor}</span>
                        <span className="opacity-80">· {meta.label}</span>
                      </span>
                    );
                  })}
                {!epistemicOpen && epistemicList.length > 4 && (
                  <span className={`text-[10.5px] ${skin.mutedText}`}>
                    +{epistemicList.length - 4}
                  </span>
                )}
              </div>
              <ChevronDownIcon
                className={`h-3.5 w-3.5 shrink-0 transition-transform duration-150 ${
                  epistemicOpen ? "rotate-180" : ""
                } ${skin.mutedText}`}
              />
            </button>

            {epistemicOpen && (
              <div className="mt-2 space-y-1.5">
                {epistemicList.map((ev, eIdx) => {
                  const meta = getEpistemicLevelMeta(ev.level, isDarkSurface);
                  return (
                    <div
                      key={`${key}-ep-${ev.actor}-${eIdx}`}
                      className={`rounded-lg border px-2.5 py-1.5 text-[11.5px] ${skin.divider}`}
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="font-medium">{ev.actor}</span>
                        <span
                          className={`rounded border px-1.5 py-0.5 text-[10.5px] font-medium ${meta.chipClass}`}
                        >
                          {meta.label}
                        </span>
                        {ev.source?.trim() && (
                          <span className={`text-[11px] ${skin.mutedText}`}>
                            来源：{ev.source}
                          </span>
                        )}
                      </div>
                      {ev.knownDetail?.trim() && (
                        <p className="mt-1 font-serif text-[12px] leading-snug opacity-90">
                          已知：{ev.knownDetail}
                        </p>
                      )}
                      {ev.blindSpot?.trim() && (
                        <p
                          className={`mt-1 text-[11.5px] leading-snug ${
                            isDarkSurface ? "text-amber-300/90" : "text-amber-700"
                          }`}
                        >
                          盲区：{ev.blindSpot}
                        </p>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </div>
    );
  };

  const tabs: Array<{
    id: UniversalTabId;
    label: string;
    count?: number;
    icon: React.FC<{ className?: string }>;
  }> = [
    { id: "characters", label: "人物", count: characters.length, icon: UsersIcon },
    { id: "scene", label: "场景", icon: HomeIcon },
    { id: "relations", label: "关系", count: relationships.length, icon: LinkIcon },
    {
      id: "commitments",
      label: "约定",
      count: activeCommitments.length > 0 ? activeCommitments.length : commitments.length,
      icon: BookmarkIcon,
    },
    { id: "map", label: "地图", count: locations.length, icon: MapIcon },
  ];

  return (
    <section
      data-testid="universal-status-bar"
      data-universal-theme={resolvedTheme}
      data-perspective-mode={perspectiveMode}
      className={`w-full overflow-hidden rounded-xl border font-sans transition-colors ${skin.shell} ${className}`}
    >
      {/* Collapsed 1-row summary strip (~40px) */}
      <div className="flex min-h-[40px] flex-wrap items-center justify-between gap-2 px-3 py-1.5 sm:flex-nowrap">
        <button
          type="button"
          aria-expanded={expanded}
          onClick={() => setExpanded((prev) => !prev)}
          className={`flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 rounded-lg px-1.5 py-1 text-left text-[12.5px] transition-colors ${skin.stripHover}`}
        >
          <span className={`inline-flex shrink-0 items-center gap-1 font-medium ${skin.accentText}`}>
            <ThemeEmblemIcon className="h-3.5 w-3.5" />
          </span>

          {hasContent ? (
            <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-0.5">
              {scene?.timeLabel?.trim() && (
                <span className="inline-flex min-w-0 items-center gap-1 text-[12.5px]">
                  <ClockIcon className={`h-3.5 w-3.5 shrink-0 ${skin.mutedText}`} />
                  <span className="max-w-[140px] truncate">{scene.timeLabel}</span>
                </span>
              )}
              {scene?.currentLocationName?.trim() && (
                <span className="inline-flex min-w-0 items-center gap-1 text-[12.5px] font-medium">
                  <MapPinIcon className={`h-3.5 w-3.5 shrink-0 ${skin.accentText}`} />
                  <span className="max-w-[170px] truncate">{scene.currentLocationName}</span>
                </span>
              )}
              <span className={`inline-flex shrink-0 items-center gap-1 text-[12px] ${skin.mutedText}`}>
                <UsersIcon className="h-3.5 w-3.5" />
                <span>{presentCount > 0 ? `${presentCount} 在场` : `${characters.length} 人物`}</span>
              </span>
              {commitments.length > 0 && (
                <span className={`inline-flex shrink-0 items-center gap-1 text-[12px] ${skin.mutedText}`}>
                  <BookmarkIcon className="h-3.5 w-3.5" />
                  <span>
                    {activeCommitments.length > 0
                      ? `${activeCommitments.length} 待履约`
                      : `${commitments.length} 约定`}
                  </span>
                </span>
              )}
              <span className={`inline-flex shrink-0 items-center gap-1 text-[12px] ${skin.mutedText}`}>
                <MapIcon className="h-3.5 w-3.5" />
                <span>{visitedLocationCount || locations.length} 地点</span>
              </span>
            </div>
          ) : running ? (
            <span
              data-testid="universal-status-inferring"
              className={`inline-flex min-w-0 items-center gap-1.5 truncate text-[12px] animate-pulse ${skin.accentText}`}
            >
              <SparklesIcon className="h-3.5 w-3.5 shrink-0" />
              <span className="truncate">正在推演本幕人物、场景、约定与地图档案…</span>
            </span>
          ) : (
            <span className={`truncate text-[12px] ${skin.mutedText}`}>
              尚未采集本幕世界状态 · 点击「更新状态」立刻建立人物/场景/地图档案
            </span>
          )}

          {perspectiveMode === "restricted_present" && (
            <span
              data-testid="universal-perspective-badge"
              className={`inline-flex shrink-0 items-center rounded-full border px-1.5 py-0.5 text-[10.5px] font-medium ${skin.badge}`}
            >
              在场视角
            </span>
          )}

          {worldState?.lastError && (
            <span
              className="shrink-0 rounded border border-amber-500/40 bg-amber-500/12 px-1.5 py-0.5 text-[11px] text-amber-500"
              title={worldState.lastError}
            >
              上次同步异常
            </span>
          )}
          {saving && (
            <span className={`shrink-0 text-[11px] ${skin.mutedText}`}>保存中…</span>
          )}
        </button>

        {/* Right controls: Perspective toggle + Theme pills + Refresh + Expand toggle */}
        <div
          className="flex shrink-0 flex-wrap items-center gap-1.5"
          onClick={(e) => e.stopPropagation()}
        >
          {onChangePerspectiveMode && (
            <div
              className={`inline-flex items-center rounded-lg border p-0.5 ${skin.tabBar}`}
              role="group"
              aria-label="叙事视角模式"
            >
              {PERSPECTIVE_OPTIONS.map((opt) => {
                const active = perspectiveMode === opt.value;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    disabled={saving}
                    aria-pressed={active}
                    onClick={() => {
                      if (!active) onChangePerspectiveMode(opt.value);
                    }}
                    title={opt.hint}
                    className={`cursor-pointer rounded-md border px-2 py-0.5 text-[11.5px] leading-tight transition-colors disabled:opacity-60 ${
                      active ? skin.pillActive : "border-transparent opacity-70 hover:opacity-100"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>
          )}

          <div
            className={`inline-flex items-center rounded-lg border p-0.5 ${skin.tabBar}`}
            role="group"
            aria-label="通用状态栏视觉主题"
          >
            <button
              type="button"
              aria-pressed={config.theme === "auto"}
              onClick={() => onChangeTheme("auto")}
              title={`自动按角色卡与世界书识别主题（当前：${skin.themeLabel}）`}
              className={`cursor-pointer rounded-md border px-1.5 py-0.5 text-[11.5px] leading-tight transition-colors ${
                config.theme === "auto"
                  ? skin.pillActive
                  : "border-transparent opacity-70 hover:opacity-100"
              }`}
            >
              自动
            </button>
            {THEME_OPTIONS.map((opt) => {
              const pinned = config.theme === opt.value;
              const autoMatched = config.theme === "auto" && resolvedTheme === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  aria-pressed={pinned}
                  onClick={() => onChangeTheme(pinned ? "auto" : opt.value)}
                  title={
                    pinned
                      ? `当前已固定${opt.label}主题（再次点击恢复自动识别）`
                      : autoMatched
                        ? `当前自动识别为${opt.label}主题（点击固定）`
                        : `切换至${opt.label}主题`
                  }
                  className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2 py-0.5 text-[11.5px] leading-tight transition-colors ${
                    pinned ? skin.pillActive : "border-transparent opacity-70 hover:opacity-100"
                  }`}
                >
                  {autoMatched && (
                    <span className="h-1.5 w-1.5 rounded-full bg-current opacity-65" />
                  )}
                  <span>{opt.label}</span>
                </button>
              );
            })}
          </div>

          <button
            type="button"
            disabled={running}
            onClick={onRefreshNow}
            title="根据最新剧情增量推演人物、场景与地图状态"
            className={`inline-flex cursor-pointer items-center gap-1 rounded-lg border px-2.5 py-1 text-[12px] font-medium transition-colors disabled:cursor-wait disabled:opacity-65 ${skin.actionBtn}`}
          >
            <RefreshCwIcon className={`h-3.5 w-3.5 ${running ? "animate-spin" : ""}`} />
            <span>{running ? "推演中" : hasContent ? "更新" : "更新状态"}</span>
          </button>

          <button
            type="button"
            aria-expanded={expanded}
            onClick={() => setExpanded((prev) => !prev)}
            className={`inline-flex cursor-pointer items-center gap-1 rounded-lg border px-2 py-1 text-[12px] transition-colors ${skin.actionBtn}`}
          >
            <span>{expanded ? "收起" : "展开"}</span>
            <ChevronDownIcon
              className={`h-3.5 w-3.5 transition-transform duration-150 ${
                expanded ? "rotate-180" : ""
              }`}
            />
          </button>
        </div>
      </div>

      {/* Expanded 4-Tab Panel */}
      {expanded && (
        <div className={`border-t px-3.5 pb-3.5 pt-2.5 ${skin.divider}`}>
          {/* Tab Strip */}
          <div className={`mb-3 flex flex-wrap items-center gap-1 rounded-lg border p-1 ${skin.tabBar}`}>
            {tabs.map((tab) => {
              const Icon = tab.icon;
              const isActive = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  data-testid={`universal-tab-${tab.id}`}
                  aria-selected={isActive}
                  onClick={() => setActiveTab(tab.id)}
                  className={`inline-flex flex-1 cursor-pointer items-center justify-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12.5px] transition-colors ${
                    isActive ? skin.tabActive : skin.tabInactive
                  }`}
                >
                  <Icon className="h-3.5 w-3.5 shrink-0" />
                  <span>{tab.label}</span>
                  {typeof tab.count === "number" && tab.count > 0 && (
                    <span className="text-[11px] opacity-70">{tab.count}</span>
                  )}
                </button>
              );
            })}
          </div>

          {/* TAB 1: CHARACTERS */}
          {activeTab === "characters" && (
            <div className="space-y-3">
              {sortedCharacters.length === 0 ? (
                <div className={`rounded-xl border p-4 text-center text-[12.5px] ${skin.subtleCard}`}>
                  <p className="font-medium">暂无人物状态档案</p>
                  <p className={`mt-1 text-[12px] ${skin.mutedText}`}>
                    点击上方「更新状态」后，将自动记录在场人物的衣物描写、身体神态、随身物品与题材属性。
                  </p>
                </div>
              ) : (
                <>
                  {/* Character Selector Pills */}
                  <div className="flex flex-wrap items-center gap-1.5">
                    {sortedCharacters.map((ch) => {
                      const key = ch.id || ch.name;
                      const isSelected = (selectedCharacter?.id || selectedCharacter?.name) === key;
                      return (
                        <button
                          key={key}
                          type="button"
                          onClick={() => {
                            setSelectedCharId(key);
                            setEditingChar(false);
                            setCharDraft(null);
                          }}
                          className={`inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-1 text-[12px] transition-colors ${
                            isSelected
                              ? skin.pillActive
                              : `${skin.pillInactive} ${ch.present ? "" : "opacity-75"}`
                          }`}
                        >
                          <span
                            className={`h-2 w-2 rounded-full ${
                              ch.present ? "bg-emerald-500" : "bg-current opacity-35"
                            }`}
                          />
                          <span className="font-medium">{ch.name}</span>
                          {!ch.present && ch.locationName && (
                            <span className="text-[11px] opacity-70">@ {ch.locationName}</span>
                          )}
                        </button>
                      );
                    })}
                  </div>

                  {/* Selected Character Structured Grid */}
                  {selectedCharacter && (
                    <div className="space-y-2.5">
                      {/* Character Top Bar */}
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-[14px] font-semibold">
                            {selectedCharacter.name}
                          </span>
                          <span
                            className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11.5px] ${
                              selectedCharacter.present ? skin.badge : skin.chip
                            }`}
                          >
                            <MapPinIcon className="h-3 w-3" />
                            <span>
                              {selectedCharacter.present
                                ? selectedCharacter.locationName || "当前在场"
                                : `别处 · ${selectedCharacter.locationName || "未知地点"}`}
                            </span>
                          </span>
                          {selectedCharacter.mood && (
                            <span className={`rounded-full border px-2 py-0.5 text-[11.5px] ${skin.chip}`}>
                              心境：{selectedCharacter.mood}
                            </span>
                          )}
                        </div>

                        {!editingChar ? (
                          <button
                            type="button"
                            onClick={() => beginEditCharacter(selectedCharacter)}
                            className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2 py-1 text-[11.5px] transition-colors ${skin.actionBtn}`}
                          >
                            <EditIcon className="h-3.5 w-3.5" />
                            <span>编辑衣着与状态</span>
                          </button>
                        ) : (
                          <div className="flex items-center gap-1.5">
                            <button
                              type="button"
                              onClick={commitCharacterEdit}
                              className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2.5 py-1 text-[11.5px] font-medium ${skin.pillActive}`}
                            >
                              <CheckIcon className="h-3.5 w-3.5" />
                              <span>保存</span>
                            </button>
                            <button
                              type="button"
                              onClick={() => {
                                setEditingChar(false);
                                setCharDraft(null);
                              }}
                              className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2 py-1 text-[11.5px] ${skin.actionBtn}`}
                            >
                              <XIcon className="h-3.5 w-3.5" />
                              <span>取消</span>
                            </button>
                          </div>
                        )}
                      </div>

                      {/* 2-Column Icon-Headed Grid: Outfit + Body/Posture */}
                      <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
                        {/* Outfit Card */}
                        <div className={`rounded-xl border p-3 ${skin.subtleCard}`}>
                          <div className={`mb-2 flex items-center gap-1.5 text-[12px] font-semibold ${skin.accentText}`}>
                            <ShirtIcon className="h-3.5 w-3.5" />
                            <span>衣物描写</span>
                          </div>
                          {editingChar && charDraft ? (
                            <div className="space-y-2 text-[12px]">
                              <label className="block">
                                <span className={`mb-0.5 block text-[11px] ${skin.mutedText}`}>外装</span>
                                <input
                                  type="text"
                                  value={charDraft.outfitOuter}
                                  onChange={(e) =>
                                    setCharDraft({ ...charDraft, outfitOuter: e.target.value })
                                  }
                                  className={`w-full rounded-md border px-2 py-1 text-[12px] outline-none ${skin.inputClass}`}
                                />
                              </label>
                              <label className="block">
                                <span className={`mb-0.5 block text-[11px] ${skin.mutedText}`}>内着</span>
                                <input
                                  type="text"
                                  value={charDraft.outfitInner}
                                  onChange={(e) =>
                                    setCharDraft({ ...charDraft, outfitInner: e.target.value })
                                  }
                                  className={`w-full rounded-md border px-2 py-1 text-[12px] outline-none ${skin.inputClass}`}
                                />
                              </label>
                              <label className="block">
                                <span className={`mb-0.5 block text-[11px] ${skin.mutedText}`}>配饰鞋袜</span>
                                <input
                                  type="text"
                                  value={charDraft.outfitAccessories}
                                  onChange={(e) =>
                                    setCharDraft({
                                      ...charDraft,
                                      outfitAccessories: e.target.value,
                                    })
                                  }
                                  className={`w-full rounded-md border px-2 py-1 text-[12px] outline-none ${skin.inputClass}`}
                                />
                              </label>
                              <label className="block">
                                <span className={`mb-0.5 block text-[11px] ${skin.mutedText}`}>衣物状态</span>
                                <input
                                  type="text"
                                  value={charDraft.outfitCondition}
                                  onChange={(e) =>
                                    setCharDraft({
                                      ...charDraft,
                                      outfitCondition: e.target.value,
                                    })
                                  }
                                  className={`w-full rounded-md border px-2 py-1 text-[12px] outline-none ${skin.inputClass}`}
                                />
                              </label>
                            </div>
                          ) : (
                            <dl className="space-y-1.5 text-[12.5px]">
                              <div className="flex gap-2">
                                <dt className={`w-14 shrink-0 text-[11.5px] ${skin.mutedText}`}>外装</dt>
                                <dd className="min-w-0 flex-1 font-serif leading-snug">
                                  {selectedCharacter.outfitOuter || "—"}
                                </dd>
                              </div>
                              <div className="flex gap-2">
                                <dt className={`w-14 shrink-0 text-[11.5px] ${skin.mutedText}`}>内着</dt>
                                <dd className="min-w-0 flex-1 font-serif leading-snug">
                                  {selectedCharacter.outfitInner || "—"}
                                </dd>
                              </div>
                              <div className="flex gap-2">
                                <dt className={`w-14 shrink-0 text-[11.5px] ${skin.mutedText}`}>配饰鞋袜</dt>
                                <dd className="min-w-0 flex-1 font-serif leading-snug">
                                  {selectedCharacter.outfitAccessories || "—"}
                                </dd>
                              </div>
                              <div className="flex gap-2">
                                <dt className={`w-14 shrink-0 text-[11.5px] ${skin.mutedText}`}>衣物状态</dt>
                                <dd className="min-w-0 flex-1 font-serif leading-snug">
                                  {selectedCharacter.outfitCondition || "—"}
                                </dd>
                              </div>
                            </dl>
                          )}
                        </div>

                        {/* Body & Mood Card */}
                        <div className={`rounded-xl border p-3 ${skin.subtleCard}`}>
                          <div className={`mb-2 flex items-center gap-1.5 text-[12px] font-semibold ${skin.accentText}`}>
                            <HeartPulseIcon className="h-3.5 w-3.5" />
                            <span>身体与神态</span>
                          </div>
                          {editingChar && charDraft ? (
                            <div className="space-y-2 text-[12px]">
                              <label className="block">
                                <span className={`mb-0.5 block text-[11px] ${skin.mutedText}`}>当下心境</span>
                                <input
                                  type="text"
                                  value={charDraft.mood}
                                  onChange={(e) =>
                                    setCharDraft({ ...charDraft, mood: e.target.value })
                                  }
                                  className={`w-full rounded-md border px-2 py-1 text-[12px] outline-none ${skin.inputClass}`}
                                />
                              </label>
                              <label className="block">
                                <span className={`mb-0.5 block text-[11px] ${skin.mutedText}`}>体态神情</span>
                                <input
                                  type="text"
                                  value={charDraft.bodyPosture}
                                  onChange={(e) =>
                                    setCharDraft({ ...charDraft, bodyPosture: e.target.value })
                                  }
                                  className={`w-full rounded-md border px-2 py-1 text-[12px] outline-none ${skin.inputClass}`}
                                />
                              </label>
                              <label className="block">
                                <span className={`mb-0.5 block text-[11px] ${skin.mutedText}`}>身体状态与体征</span>
                                <textarea
                                  rows={2}
                                  value={charDraft.bodyCondition}
                                  onChange={(e) =>
                                    setCharDraft({ ...charDraft, bodyCondition: e.target.value })
                                  }
                                  className={`w-full rounded-md border px-2 py-1 text-[12px] outline-none ${skin.inputClass}`}
                                />
                              </label>
                            </div>
                          ) : (
                            <dl className="space-y-1.5 text-[12.5px]">
                              <div className="flex gap-2">
                                <dt className={`w-14 shrink-0 text-[11.5px] ${skin.mutedText}`}>体态神情</dt>
                                <dd className="min-w-0 flex-1 font-serif leading-snug">
                                  {selectedCharacter.bodyPosture || "—"}
                                </dd>
                              </div>
                              <div className="flex gap-2">
                                <dt className={`w-14 shrink-0 text-[11.5px] ${skin.mutedText}`}>身体体征</dt>
                                <dd className="min-w-0 flex-1 font-serif leading-snug">
                                  {selectedCharacter.bodyCondition || "—"}
                                </dd>
                              </div>
                              <div className="flex gap-2">
                                <dt className={`w-14 shrink-0 text-[11.5px] ${skin.mutedText}`}>当下心境</dt>
                                <dd className="min-w-0 flex-1">
                                  {selectedCharacter.mood ? (
                                    <span className={`inline-block rounded-md border px-2 py-0.5 text-[11.5px] ${skin.badge}`}>
                                      {selectedCharacter.mood}
                                    </span>
                                  ) : (
                                    "—"
                                  )}
                                </dd>
                              </div>
                            </dl>
                          )}
                        </div>
                      </div>

                      {/* Inventory + Theme Stats */}
                      <div className={`rounded-xl border p-3 ${skin.subtleCard}`}>
                        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
                          <div>
                            <div className={`mb-1.5 flex items-center gap-1.5 text-[12px] font-semibold ${skin.accentText}`}>
                              <BackpackIcon className="h-3.5 w-3.5" />
                              <span>随身物品</span>
                            </div>
                            {selectedCharacter.inventory && selectedCharacter.inventory.length > 0 ? (
                              <div className="flex flex-wrap gap-1.5">
                                {selectedCharacter.inventory.map((item, idx) => (
                                  <span
                                    key={`${selectedCharacter.id}-inv-${idx}`}
                                    className={`rounded-md border px-2 py-0.5 text-[11.5px] ${skin.chip}`}
                                  >
                                    {item}
                                  </span>
                                ))}
                              </div>
                            ) : (
                              <p className={`text-[12px] ${skin.mutedText}`}>暂无随身物品记录</p>
                            )}
                          </div>

                          <div>
                            <div className={`mb-1.5 flex items-center gap-1.5 text-[12px] font-semibold ${skin.accentText}`}>
                              <SparklesIcon className="h-3.5 w-3.5" />
                              <span>题材属性 · {skin.themeLabel}</span>
                            </div>
                            {selectedCharacter.themeStats &&
                            Object.keys(selectedCharacter.themeStats).length > 0 ? (
                              <div className="flex flex-wrap gap-1.5">
                                {Object.entries(selectedCharacter.themeStats).map(([k, v]) => (
                                  <span
                                    key={k}
                                    className={`inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[11.5px] ${skin.chip}`}
                                  >
                                    <span className="opacity-70">{k}</span>
                                    <span className="font-medium">{v}</span>
                                  </span>
                                ))}
                              </div>
                            ) : (
                              <p className={`text-[12px] ${skin.mutedText}`}>暂无题材属性条目</p>
                            )}
                          </div>
                        </div>
                      </div>
                    </div>
                  )}
                </>
              )}
            </div>
          )}

          {/* TAB 2: SCENE & PERSISTENT ENVIRONMENT */}
          {activeTab === "scene" && (
            <div className="space-y-3">
              {/* Current Location Header */}
              <div className={`rounded-xl border p-3 ${skin.subtleCard}`}>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <MapPinIcon className={`h-4 w-4 shrink-0 ${skin.accentText}`} />
                    {currentLocationParent && (
                      <>
                        <span className={`text-[12px] ${skin.mutedText}`}>
                          {currentLocationParent.name}
                        </span>
                        <span className={`text-[12px] ${skin.mutedText}`}>/</span>
                      </>
                    )}
                    <span className="text-[13.5px] font-semibold">
                      {scene?.currentLocationName || currentLocationNode?.name || "尚未定位场景"}
                    </span>
                  </div>

                  <div className={`flex flex-wrap items-center gap-2 text-[12px] ${skin.mutedText}`}>
                    {scene?.timeLabel && (
                      <span className="inline-flex items-center gap-1">
                        <ClockIcon className="h-3.5 w-3.5" />
                        <span>{scene.timeLabel}</span>
                      </span>
                    )}
                    {scene?.weatherLabel && (
                      <span className="inline-flex items-center gap-1">
                        <CloudIcon className="h-3.5 w-3.5" />
                        <span>{scene.weatherLabel}</span>
                      </span>
                    )}
                    {scene?.atmosphere && (
                      <span className={`rounded-md border px-2 py-0.5 text-[11.5px] ${skin.chip}`}>
                        {scene.atmosphere}
                      </span>
                    )}
                  </div>
                </div>

                {/* Persistent environment description */}
                <div className={`mt-2.5 border-t pt-2.5 ${skin.divider}`}>
                  <div className={`mb-1 text-[11.5px] font-medium ${skin.mutedText}`}>
                    持续环境描写
                  </div>
                  {currentLocationNode?.persistentDesc?.trim() ? (
                    <p className="font-serif text-[13px] leading-relaxed">
                      {currentLocationNode.persistentDesc}
                    </p>
                  ) : (
                    <p className={`text-[12px] ${skin.mutedText}`}>
                      暂无持久场景描写，更新状态后将自动沉淀本房间的空间陈设与光线氛围。
                    </p>
                  )}
                </div>

                {/* Persistent Details / Traces with inline add & delete */}
                <div className={`mt-2.5 border-t pt-2.5 ${skin.divider}`}>
                  <div className="mb-1.5 flex items-center justify-between gap-2">
                    <span className={`text-[11.5px] font-medium ${skin.mutedText}`}>
                      留存物件与痕迹
                    </span>
                    {!addingDetail && (
                      <button
                        type="button"
                        onClick={() => setAddingDetail(true)}
                        className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2 py-0.5 text-[11.5px] transition-colors ${skin.actionBtn}`}
                      >
                        <PlusIcon className="h-3 w-3" />
                        <span>添加留痕</span>
                      </button>
                    )}
                  </div>

                  {addingDetail && (
                    <div className="mb-2 flex items-center gap-1.5">
                      <input
                        type="text"
                        value={newDetailText}
                        onChange={(e) => setNewDetailText(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault();
                            handleAddLocationDetail();
                          } else if (e.key === "Escape") {
                            setAddingDetail(false);
                            setNewDetailText("");
                          }
                        }}
                        placeholder="例如：桌角留着半杯已凉的红茶与折角的便签"
                        className={`min-w-0 flex-1 rounded-md border px-2.5 py-1 text-[12px] outline-none ${skin.inputClass}`}
                        autoFocus
                      />
                      <button
                        type="button"
                        onClick={handleAddLocationDetail}
                        className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2.5 py-1 text-[11.5px] font-medium ${skin.pillActive}`}
                      >
                        <CheckIcon className="h-3.5 w-3.5" />
                        <span>钉住</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          setAddingDetail(false);
                          setNewDetailText("");
                        }}
                        className={`inline-flex cursor-pointer items-center rounded-md border p-1 ${skin.actionBtn}`}
                        aria-label="取消添加留痕"
                      >
                        <XIcon className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  )}

                  {currentLocationNode?.persistentDetails &&
                  currentLocationNode.persistentDetails.length > 0 ? (
                    <ul className="space-y-1.5">
                      {currentLocationNode.persistentDetails.map((detail, idx) => (
                        <li
                          key={`scene-detail-${idx}`}
                          className={`group flex items-start justify-between gap-2 rounded-lg border px-2.5 py-1.5 font-serif text-[12.5px] leading-snug ${skin.divider}`}
                        >
                          <span>{detail}</span>
                          <button
                            type="button"
                            onClick={() => handleDeleteLocationDetail(idx)}
                            title="移除这条场景留痕"
                            aria-label="移除这条场景留痕"
                            className="shrink-0 cursor-pointer rounded p-0.5 opacity-40 transition-opacity hover:opacity-100"
                          >
                            <Trash2Icon className="h-3.5 w-3.5" />
                          </button>
                        </li>
                      ))}
                    </ul>
                  ) : (
                    <p className={`text-[12px] ${skin.mutedText}`}>
                      暂无留存痕迹，可点击「添加留痕」手动钉住关键物件。
                    </p>
                  )}
                </div>
              </div>

              {/* Recent Events Timeline */}
              <div className={`rounded-xl border p-3 ${skin.subtleCard}`}>
                <div className={`mb-2 flex items-center gap-1.5 text-[12px] font-semibold ${skin.accentText}`}>
                  <ScrollTextIcon className="h-3.5 w-3.5" />
                  <span>本幕与近期事件记录</span>
                </div>
                {scene?.recentEvents && scene.recentEvents.length > 0 ? (
                  <ol className="space-y-2">
                    {scene.recentEvents.map((ev, idx) => (
                      <li
                        key={ev.id || `ev-${idx}`}
                        className={`relative border-l-2 pl-3 ${skin.divider}`}
                      >
                        <div className={`flex flex-wrap items-center gap-2 text-[11.5px] ${skin.mutedText}`}>
                          {ev.timeLabel && <span>{ev.timeLabel}</span>}
                          {ev.locationName && (
                            <span className="inline-flex items-center gap-0.5">
                              <MapPinIcon className="h-3 w-3" />
                              <span>{ev.locationName}</span>
                            </span>
                          )}
                        </div>
                        <p className="mt-0.5 font-serif text-[12.5px] leading-snug">
                          {ev.summary}
                        </p>
                        {ev.participants && ev.participants.length > 0 && (
                          <div className="mt-1 flex flex-wrap gap-1">
                            {ev.participants.map((p, pIdx) => (
                              <span
                                key={`${ev.id}-p-${pIdx}`}
                                className={`rounded border px-1.5 py-0.5 text-[10.5px] ${skin.chip}`}
                              >
                                {p}
                              </span>
                            ))}
                          </div>
                        )}
                      </li>
                    ))}
                  </ol>
                ) : (
                  <p className={`text-[12px] ${skin.mutedText}`}>暂无事件时间线记录。</p>
                )}
              </div>
            </div>
          )}

          {/* TAB 3: RELATIONSHIPS */}
          {activeTab === "relations" && (
            <div className="space-y-2.5">
              {relationships.length === 0 ? (
                <div className={`rounded-xl border p-4 text-center text-[12.5px] ${skin.subtleCard}`}>
                  <p className="font-medium">暂无人物关系记录</p>
                  <p className={`mt-1 text-[12px] ${skin.mutedText}`}>
                    随着互动推进，将自动追踪角色间的称呼、好感、信任、张力以及未履行的约定。
                  </p>
                </div>
              ) : (
                <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
                  {relationships.map((rel, idx) => (
                    <div
                      key={rel.id || `rel-${idx}`}
                      className={`rounded-xl border p-3 ${skin.subtleCard}`}
                    >
                      <div className="flex flex-wrap items-center justify-between gap-1.5">
                        <div className="flex flex-wrap items-center gap-1.5 text-[13px] font-semibold">
                          <span>{rel.sourceName}</span>
                          <LinkIcon className={`h-3.5 w-3.5 ${skin.accentText}`} />
                          <span>{rel.targetName}</span>
                        </div>
                        <div className="flex flex-wrap items-center gap-1">
                          {rel.roleLabel && (
                            <span className={`rounded border px-1.5 py-0.5 text-[11px] ${skin.badge}`}>
                              {rel.roleLabel}
                            </span>
                          )}
                          {rel.addressTerm && (
                            <span className={`rounded border px-1.5 py-0.5 text-[11px] ${skin.chip}`}>
                              称呼：{rel.addressTerm}
                            </span>
                          )}
                        </div>
                      </div>

                      {/* Metric Progress Bars */}
                      {(rel.affinity != null || rel.trust != null || rel.tension != null) && (
                        <div className="mt-2.5 space-y-1.5 text-[11.5px]">
                          {rel.affinity != null && (
                            <div className="flex items-center gap-2">
                              <span className={`w-10 shrink-0 ${skin.mutedText}`}>好感</span>
                              <div className={`h-1.5 flex-1 overflow-hidden rounded-full ${skin.barTrack}`}>
                                <div
                                  className={`h-full rounded-full transition-all ${skin.barAffinity}`}
                                  style={{ width: `${formatMetricBarWidth(rel.affinity)}%` }}
                                />
                              </div>
                              <span className="w-8 text-right font-mono text-[11px]">
                                {rel.affinity}
                              </span>
                            </div>
                          )}
                          {rel.trust != null && (
                            <div className="flex items-center gap-2">
                              <span className={`w-10 shrink-0 ${skin.mutedText}`}>信任</span>
                              <div className={`h-1.5 flex-1 overflow-hidden rounded-full ${skin.barTrack}`}>
                                <div
                                  className={`h-full rounded-full transition-all ${skin.barTrust}`}
                                  style={{ width: `${formatMetricBarWidth(rel.trust)}%` }}
                                />
                              </div>
                              <span className="w-8 text-right font-mono text-[11px]">
                                {rel.trust}
                              </span>
                            </div>
                          )}
                          {rel.tension != null && (
                            <div className="flex items-center gap-2">
                              <span className={`w-10 shrink-0 ${skin.mutedText}`}>张力</span>
                              <div className={`h-1.5 flex-1 overflow-hidden rounded-full ${skin.barTrack}`}>
                                <div
                                  className={`h-full rounded-full transition-all ${skin.barTension}`}
                                  style={{ width: `${formatMetricBarWidth(rel.tension)}%` }}
                                />
                              </div>
                              <span className="w-8 text-right font-mono text-[11px]">
                                {rel.tension}
                              </span>
                            </div>
                          )}
                        </div>
                      )}

                      {rel.summary && (
                        <p className="mt-2 font-serif text-[12.5px] leading-snug opacity-90">
                          {rel.summary}
                        </p>
                      )}

                      {rel.promises && rel.promises.length > 0 && (
                        <div className={`mt-2 border-t pt-2 ${skin.divider}`}>
                          <div className={`mb-1 text-[11px] font-medium ${skin.mutedText}`}>
                            关键约定与矛盾
                          </div>
                          <ul className="space-y-0.5 font-serif text-[12px] leading-snug opacity-90">
                            {rel.promises.map((pr, pIdx) => (
                              <li key={`${rel.id}-pr-${pIdx}`} className="flex items-start gap-1.5">
                                <span className="mt-[6px] h-1 w-1 shrink-0 rounded-full bg-current opacity-55" />
                                <span>{pr}</span>
                              </li>
                            ))}
                          </ul>
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* TAB 4: COMMITMENTS & EPISTEMIC TRACKER */}
          {activeTab === "commitments" && (
            <div className="space-y-3">
              {commitments.length === 0 ? (
                <div className={`rounded-xl border p-4 text-center text-[12.5px] ${skin.subtleCard}`}>
                  <p className="font-medium">暂无约定与线索追踪记录</p>
                  <p className={`mt-1 text-[12px] ${skin.mutedText}`}>
                    随着剧情推进，将自动记录角色间的承诺、截止期限以及各方已知与盲区状态。
                  </p>
                </div>
              ) : (
                <>
                  {activeCommitments.length > 0 && (
                    <div className="space-y-2">
                      <div className="flex items-center justify-between gap-2">
                        <span className={`text-[11.5px] font-semibold ${skin.accentText}`}>
                          进行中 / 延期 ({activeCommitments.length})
                        </span>
                        <span className={`text-[11px] ${skin.mutedText}`}>
                          当前投影：{perspectiveMode === "restricted_present" ? "在场视角" : "全知视角"}
                        </span>
                      </div>
                      <div className="space-y-2">
                        {activeCommitments.map((item, idx) => renderCommitmentCard(item, idx))}
                      </div>
                    </div>
                  )}

                  {closedCommitments.length > 0 && (
                    <div className="space-y-2">
                      {activeCommitments.length > 0 ? (
                        <button
                          type="button"
                          aria-expanded={showClosedCommitments}
                          onClick={() => setShowClosedCommitments((prev) => !prev)}
                          className={`flex w-full cursor-pointer items-center justify-between rounded-lg border px-2.5 py-1.5 text-[11.5px] transition-colors ${skin.actionBtn}`}
                        >
                          <span>已结项约定 ({closedCommitments.length})</span>
                          <ChevronDownIcon
                            className={`h-3.5 w-3.5 transition-transform duration-150 ${
                              showClosedCommitments ? "rotate-180" : ""
                            }`}
                          />
                        </button>
                      ) : (
                        <div className={`text-[11.5px] font-semibold ${skin.mutedText}`}>
                          已结项约定 ({closedCommitments.length})
                        </div>
                      )}

                      {(showClosedCommitments || activeCommitments.length === 0) && (
                        <div className="space-y-2 opacity-90">
                          {closedCommitments.map((item, idx) =>
                            renderCommitmentCard(item, activeCommitments.length + idx),
                          )}
                        </div>
                      )}
                    </div>
                  )}
                </>
              )}
            </div>
          )}

          {/* TAB 5: TWO-LEVEL INTERACTIVE SVG MAP */}
          {activeTab === "map" && (
            <React.Suspense fallback={null}>
              <TheaterUniversalMap
                theme={resolvedTheme}
                isDarkSurface={isDarkSurface}
                locations={locations}
                characters={characters}
                currentLocationId={scene?.currentLocationId}
                currentLocationName={scene?.currentLocationName}
                customMapImagePath={config.customMapImagePath}
              />
            </React.Suspense>
          )}
        </div>
      )}
    </section>
  );
};
