import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type {
  TheaterUniversalCharacterState,
  TheaterUniversalLocationNode,
  TheaterUniversalResolvedTheme,
} from "../../../Service/theaterApi";
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  CompassIcon,
  HomeIcon,
  MapIcon,
  MapPinIcon,
  PlusIcon,
  UsersIcon,
} from "../TheaterIcons";

export interface TheaterUniversalMapProps {
  theme: TheaterUniversalResolvedTheme;
  isDarkSurface: boolean;
  locations: TheaterUniversalLocationNode[];
  characters: TheaterUniversalCharacterState[];
  currentLocationId?: string | null;
  currentLocationName?: string | null;
  customMapImagePath?: string | null;
  onSelectLocation?: (location: TheaterUniversalLocationNode) => void;
  className?: string;
}

interface PositionedNode {
  node: TheaterUniversalLocationNode;
  x: number; // center x in BASE_VIEWBOX_WIDTH x canvasHeight viewBox
  y: number; // center y in BASE_VIEWBOX_WIDTH x canvasHeight viewBox
  w: number;
  h: number;
}

interface ComputedMapLayout {
  nodes: PositionedNode[];
  height: number;
}

const BASE_VIEWBOX_WIDTH = 680;
const BASE_VIEWBOX_HEIGHT = 300;
const MIN_MAP_ZOOM = 0.75;
const MAX_MAP_ZOOM = 2.4;
const MAP_ZOOM_STEP = 1.2;

interface MapPalette {
  svgBg: string;
  svgGrid: string;
  accent: string;
  accentSecondary: string;
  accentSoft: string;
  edgeStroke: string;
  edgeActiveStroke: string;
  nodeFill: string;
  nodeFillCurrent: string;
  nodeFillSelected: string;
  nodeBorder: string;
  nodeBorderMuted: string;
  textPrimary: string;
  textMuted: string;
  badgeBg: string;
  badgeText: string;
  cardClass: string;
  chipClass: string;
  buttonClass: string;
  buttonAccentClass: string;
  dividerClass: string;
}

function getMapPalette(theme: TheaterUniversalResolvedTheme, isDark: boolean): MapPalette {
  if (theme === "xianxia") {
    return isDark
      ? {
          svgBg: "#171411",
          svgGrid: "rgba(212, 175, 55, 0.11)",
          accent: "#D4AF37",
          accentSecondary: "#C44536",
          accentSoft: "rgba(212, 175, 55, 0.16)",
          edgeStroke: "rgba(212, 175, 55, 0.34)",
          edgeActiveStroke: "rgba(196, 69, 54, 0.85)",
          nodeFill: "#201B16",
          nodeFillCurrent: "#2B1E18",
          nodeFillSelected: "#272017",
          nodeBorder: "rgba(212, 175, 55, 0.42)",
          nodeBorderMuted: "rgba(212, 175, 55, 0.24)",
          textPrimary: "#F4EAD5",
          textMuted: "#B7A688",
          badgeBg: "rgba(196, 69, 54, 0.22)",
          badgeText: "#F5C2B8",
          cardClass: "border-[#D4AF37]/25 bg-[#1B1713]/90 text-[#F4EAD5]",
          chipClass: "border-[#D4AF37]/25 bg-[#D4AF37]/10 text-[#E9D396]",
          buttonClass:
            "border-[#D4AF37]/25 bg-[#231D17] text-[#E6D6B8] hover:border-[#D4AF37]/50 hover:text-[#F8EDD6]",
          buttonAccentClass:
            "border-[#C44536]/55 bg-[#C44536]/20 text-[#F8CEC6] hover:bg-[#C44536]/30",
          dividerClass: "border-[#D4AF37]/20",
        }
      : {
          svgBg: "#F7F1E3",
          svgGrid: "rgba(140, 107, 50, 0.14)",
          accent: "#8E3535",
          accentSecondary: "#8C6B32",
          accentSoft: "rgba(142, 53, 53, 0.12)",
          edgeStroke: "rgba(140, 107, 50, 0.42)",
          edgeActiveStroke: "rgba(142, 53, 53, 0.85)",
          nodeFill: "#FDF9F0",
          nodeFillCurrent: "#FAF0E4",
          nodeFillSelected: "#FBF5E8",
          nodeBorder: "rgba(140, 107, 50, 0.48)",
          nodeBorderMuted: "rgba(140, 107, 50, 0.28)",
          textPrimary: "#2E2219",
          textMuted: "#735F47",
          badgeBg: "rgba(142, 53, 53, 0.12)",
          badgeText: "#7C2A2A",
          cardClass: "border-[#8C6B32]/30 bg-[#FBF7EE]/95 text-[#2E2219]",
          chipClass: "border-[#8C6B32]/30 bg-[#8C6B32]/10 text-[#6F5223]",
          buttonClass:
            "border-[#8C6B32]/30 bg-[#F6EFE0] text-[#4C3A28] hover:border-[#8E3535]/45 hover:text-[#2E2219]",
          buttonAccentClass:
            "border-[#8E3535]/45 bg-[#8E3535]/10 text-[#7C2A2A] hover:bg-[#8E3535]/18",
          dividerClass: "border-[#8C6B32]/20",
        };
  }

  if (theme === "fantasy") {
    return isDark
      ? {
          svgBg: "#141220",
          svgGrid: "rgba(167, 139, 250, 0.12)",
          accent: "#C5A265",
          accentSecondary: "#A78BFA",
          accentSoft: "rgba(167, 139, 250, 0.16)",
          edgeStroke: "rgba(197, 162, 101, 0.34)",
          edgeActiveStroke: "rgba(167, 139, 250, 0.85)",
          nodeFill: "#1C182B",
          nodeFillCurrent: "#251E38",
          nodeFillSelected: "#221D34",
          nodeBorder: "rgba(197, 162, 101, 0.45)",
          nodeBorderMuted: "rgba(167, 139, 250, 0.26)",
          textPrimary: "#EFEAF8",
          textMuted: "#ACA3C4",
          badgeBg: "rgba(167, 139, 250, 0.18)",
          badgeText: "#DDD6FE",
          cardClass: "border-[#C5A265]/28 bg-[#181426]/92 text-[#EFEAF8]",
          chipClass: "border-[#A78BFA]/30 bg-[#A78BFA]/12 text-[#DDD6FE]",
          buttonClass:
            "border-[#C5A265]/28 bg-[#211C33] text-[#DDD6EE] hover:border-[#C5A265]/55 hover:text-white",
          buttonAccentClass:
            "border-[#C5A265]/55 bg-[#C5A265]/18 text-[#F5E0B5] hover:bg-[#C5A265]/28",
          dividerClass: "border-[#C5A265]/20",
        }
      : {
          svgBg: "#F5F2FA",
          svgGrid: "rgba(109, 76, 154, 0.13)",
          accent: "#6D4C9A",
          accentSecondary: "#9A7432",
          accentSoft: "rgba(109, 76, 154, 0.11)",
          edgeStroke: "rgba(154, 116, 50, 0.42)",
          edgeActiveStroke: "rgba(109, 76, 154, 0.85)",
          nodeFill: "#FCFBFF",
          nodeFillCurrent: "#F3ECFC",
          nodeFillSelected: "#F6F1FC",
          nodeBorder: "rgba(154, 116, 50, 0.45)",
          nodeBorderMuted: "rgba(109, 76, 154, 0.26)",
          textPrimary: "#261E34",
          textMuted: "#685B7C",
          badgeBg: "rgba(109, 76, 154, 0.12)",
          badgeText: "#5B3B87",
          cardClass: "border-[#9A7432]/30 bg-[#FAF8FD]/95 text-[#261E34]",
          chipClass: "border-[#6D4C9A]/25 bg-[#6D4C9A]/10 text-[#5B3B87]",
          buttonClass:
            "border-[#9A7432]/30 bg-[#F3EEF9] text-[#45365C] hover:border-[#6D4C9A]/45 hover:text-[#261E34]",
          buttonAccentClass:
            "border-[#6D4C9A]/45 bg-[#6D4C9A]/10 text-[#5B3B87] hover:bg-[#6D4C9A]/18",
          dividerClass: "border-[#9A7432]/20",
        };
  }

  // modern
  return isDark
    ? {
        svgBg: "#0F1724",
        svgGrid: "rgba(96, 165, 250, 0.11)",
        accent: "#60A5FA",
        accentSecondary: "#38BDF8",
        accentSoft: "rgba(96, 165, 250, 0.16)",
        edgeStroke: "rgba(148, 163, 184, 0.34)",
        edgeActiveStroke: "rgba(96, 165, 250, 0.88)",
        nodeFill: "#162033",
        nodeFillCurrent: "#1A2B45",
        nodeFillSelected: "#19263D",
        nodeBorder: "rgba(96, 165, 250, 0.38)",
        nodeBorderMuted: "rgba(148, 163, 184, 0.25)",
        textPrimary: "#E2E8F0",
        textMuted: "#94A3B8",
        badgeBg: "rgba(96, 165, 250, 0.18)",
        badgeText: "#BFDBFE",
        cardClass: "border-slate-700/70 bg-slate-900/80 text-slate-100",
        chipClass: "border-sky-400/25 bg-sky-400/10 text-sky-200",
        buttonClass:
          "border-slate-700/80 bg-slate-800/80 text-slate-200 hover:border-sky-400/50 hover:text-white",
        buttonAccentClass:
          "border-sky-400/50 bg-sky-500/18 text-sky-100 hover:bg-sky-500/28",
        dividerClass: "border-slate-700/60",
      }
    : {
        svgBg: "#F4F7FB",
        svgGrid: "rgba(37, 99, 235, 0.11)",
        accent: "#2563EB",
        accentSecondary: "#0284C7",
        accentSoft: "rgba(37, 99, 235, 0.10)",
        edgeStroke: "rgba(100, 116, 139, 0.36)",
        edgeActiveStroke: "rgba(37, 99, 235, 0.85)",
        nodeFill: "#FFFFFF",
        nodeFillCurrent: "#EFF6FF",
        nodeFillSelected: "#F1F5FD",
        nodeBorder: "rgba(37, 99, 235, 0.36)",
        nodeBorderMuted: "rgba(148, 163, 184, 0.45)",
        textPrimary: "#0F172A",
        textMuted: "#64748B",
        badgeBg: "rgba(37, 99, 235, 0.10)",
        badgeText: "#1D4ED8",
        cardClass: "border-slate-200/90 bg-white/92 text-slate-900",
        chipClass: "border-blue-500/20 bg-blue-500/8 text-blue-700",
        buttonClass:
          "border-slate-200 bg-slate-50 text-slate-700 hover:border-blue-400/50 hover:text-slate-950",
        buttonAccentClass:
          "border-blue-500/40 bg-blue-500/10 text-blue-700 hover:bg-blue-500/18",
        dividerClass: "border-slate-200/80",
      };
}

function formatLocationKind(kind: string): string {
  switch (kind.trim().toLowerCase()) {
    case "region":
      return "区域";
    case "building":
      return "建筑";
    case "room":
      return "室内";
    case "landmark":
      return "地标";
    default:
      return kind.trim() || "地点";
  }
}

function truncateSvgLabel(text: string, maxChars: number): string {
  const trimmed = text.trim();
  if (trimmed.length <= maxChars) return trimmed;
  return `${trimmed.slice(0, Math.max(1, maxChars - 1))}…`;
}

function resolveMapImageUrl(path?: string | null): string | null {
  const raw = (path ?? "").trim();
  if (!raw) return null;
  if (/^(https?:|data:|blob:)/i.test(raw)) return raw;
  try {
    return convertFileSrc(raw);
  } catch {
    return null;
  }
}

function computeDeterministicLayout(
  nodes: TheaterUniversalLocationNode[],
  anchorNodeId: string | null,
): ComputedMapLayout {
  const count = nodes.length;
  if (count === 0) return { nodes: [], height: BASE_VIEWBOX_HEIGHT };

  // BFS deterministic ordering starting from the active/anchor node so linked nodes sit nearby.
  const visibleIds = new Set(nodes.map((n) => n.id));
  const adj = new Map<string, string[]>();
  for (const n of nodes) {
    const neighbors = new Set<string>();
    for (const target of n.connectedTo ?? []) {
      if (visibleIds.has(target) && target !== n.id) neighbors.add(target);
    }
    adj.set(n.id, Array.from(neighbors));
  }
  for (const n of nodes) {
    for (const target of n.connectedTo ?? []) {
      if (visibleIds.has(target) && target !== n.id) {
        const list = adj.get(target);
        if (list && !list.includes(n.id)) list.push(n.id);
      }
    }
  }

  const ordered: TheaterUniversalLocationNode[] = [];
  const visited = new Set<string>();
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const startNode = (anchorNodeId ? byId.get(anchorNodeId) : undefined) ?? nodes[0];

  const enqueueBfs = (seed: TheaterUniversalLocationNode) => {
    const queue: TheaterUniversalLocationNode[] = [seed];
    visited.add(seed.id);
    while (queue.length > 0) {
      const cur = queue.shift()!;
      ordered.push(cur);
      for (const nextId of adj.get(cur.id) ?? []) {
        if (!visited.has(nextId)) {
          visited.add(nextId);
          const next = byId.get(nextId);
          if (next) queue.push(next);
        }
      }
    }
  };

  if (startNode) enqueueBfs(startNode);
  for (const n of nodes) {
    if (!visited.has(n.id)) enqueueBfs(n);
  }

  // Hand-tuned non-overlapping compositions for 1..6 nodes on 680x300 viewBox.
  if (count === 1) {
    return {
      nodes: [{ node: ordered[0], x: 340, y: 150, w: 160, h: 58 }],
      height: BASE_VIEWBOX_HEIGHT,
    };
  }
  if (count === 2) {
    return {
      nodes: [
        { node: ordered[0], x: 200, y: 150, w: 152, h: 56 },
        { node: ordered[1], x: 480, y: 150, w: 152, h: 56 },
      ],
      height: BASE_VIEWBOX_HEIGHT,
    };
  }
  if (count === 3) {
    const pts = [
      { x: 340, y: 88 },
      { x: 160, y: 204 },
      { x: 520, y: 204 },
    ];
    return {
      nodes: ordered.map((node, i) => ({ node, ...pts[i], w: 146, h: 54 })),
      height: BASE_VIEWBOX_HEIGHT,
    };
  }
  if (count === 4) {
    const pts = [
      { x: 176, y: 88 },
      { x: 504, y: 96 },
      { x: 186, y: 210 },
      { x: 512, y: 204 },
    ];
    return {
      nodes: ordered.map((node, i) => ({ node, ...pts[i], w: 142, h: 54 })),
      height: BASE_VIEWBOX_HEIGHT,
    };
  }
  if (count === 5) {
    const pts = [
      { x: 126, y: 92 },
      { x: 340, y: 74 },
      { x: 554, y: 92 },
      { x: 222, y: 214 },
      { x: 458, y: 214 },
    ];
    return {
      nodes: ordered.map((node, i) => ({ node, ...pts[i], w: 136, h: 52 })),
      height: BASE_VIEWBOX_HEIGHT,
    };
  }
  if (count === 6) {
    const pts = [
      { x: 126, y: 86 },
      { x: 340, y: 74 },
      { x: 554, y: 86 },
      { x: 126, y: 216 },
      { x: 340, y: 226 },
      { x: 554, y: 216 },
    ];
    return {
      nodes: ordered.map((node, i) => ({ node, ...pts[i], w: 132, h: 50 })),
      height: BASE_VIEWBOX_HEIGHT,
    };
  }

  // Spacious staggered grid for 7+ nodes: expand vertical viewBox height so bottom character
  // pills (+8px) never collide with the next row's active halo (-5px).
  const cols = count <= 9 ? 3 : 4;
  const rows = Math.ceil(count / cols);
  const padX = 28;
  const padY = 28;
  const rowPitch = 104;
  const height = Math.max(BASE_VIEWBOX_HEIGHT, padY * 2 + rows * rowPitch);
  const usableW = BASE_VIEWBOX_WIDTH - padX * 2;
  const cellW = usableW / cols;
  const w = Math.max(118, Math.min(148, Math.floor(cellW - 22)));
  const h = 50;

  return {
    height,
    nodes: ordered.map((node, idx) => {
      const r = Math.floor(idx / cols);
      const c = idx % cols;
      const rowItems = Math.min(cols, count - r * cols);
      const rowSpanW = rowItems * cellW;
      const startX = (BASE_VIEWBOX_WIDTH - rowSpanW) / 2;
      const staggerY = rows <= 2 && rowItems >= 3 ? (c % 2 === 0 ? -5 : 5) : 0;
      return {
        node,
        x: Math.round(startX + c * cellW + cellW / 2),
        y: Math.round(padY + r * rowPitch + rowPitch / 2 + staggerY),
        w,
        h,
      };
    }),
  };
}

function buildEdgePath(
  a: PositionedNode,
  b: PositionedNode,
  theme: TheaterUniversalResolvedTheme,
): string {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  if (theme === "modern") {
    // Crisp metro-line gentle curve
    const mx = (a.x + b.x) / 2;
    const my = (a.y + b.y) / 2;
    const bend = Math.abs(dy) < 20 ? -16 : 0;
    return `M ${a.x} ${a.y} Q ${mx} ${my + bend} ${b.x} ${b.y}`;
  }
  // Gentle organic arc for xianxia ink path and fantasy constellation edge
  const dist = Math.hypot(dx, dy) || 1;
  const offset = Math.min(24, dist * 0.1);
  const nx = -dy / dist;
  const ny = dx / dist;
  const cx = (a.x + b.x) / 2 + nx * offset;
  const cy = (a.y + b.y) / 2 + ny * offset;
  return `M ${a.x} ${a.y} Q ${cx.toFixed(1)} ${cy.toFixed(1)} ${b.x} ${b.y}`;
}

export const TheaterUniversalMap: React.FC<TheaterUniversalMapProps> = ({
  theme,
  isDarkSurface,
  locations,
  characters,
  currentLocationId,
  currentLocationName,
  customMapImagePath,
  onSelectLocation,
  className = "",
}) => {
  const palette = useMemo(
    () => getMapPalette(theme, isDarkSurface),
    [theme, isDarkSurface],
  );

  const locationById = useMemo(
    () => new Map(locations.map((loc) => [loc.id, loc])),
    [locations],
  );

  const childrenByParent = useMemo(() => {
    const map = new Map<string, TheaterUniversalLocationNode[]>();
    for (const loc of locations) {
      if (loc.parentId && locationById.has(loc.parentId)) {
        const list = map.get(loc.parentId) ?? [];
        list.push(loc);
        map.set(loc.parentId, list);
      }
    }
    return map;
  }, [locations, locationById]);

  const resolvedCurrentNode = useMemo(() => {
    if (currentLocationId && locationById.has(currentLocationId)) {
      return locationById.get(currentLocationId) ?? null;
    }
    const targetName = (currentLocationName ?? "").trim();
    if (targetName) {
      return locations.find((l) => l.name.trim() === targetName) ?? null;
    }
    return null;
  }, [currentLocationId, currentLocationName, locationById, locations]);

  // Hierarchy navigation: null = Region / World Overview; string = indoor children of that parentId
  const [viewParentId, setViewParentId] = useState<string | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [zoom, setZoom] = useState<number>(1);
  const [pan, setPan] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const [isDragging, setIsDragging] = useState(false);

  const prevCurrentNodeIdRef = useRef<string | null | undefined>(undefined);
  const viewParentIdRef = useRef<string | null>(viewParentId);
  viewParentIdRef.current = viewParentId;
  const svgContainerRef = useRef<HTMLDivElement | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const dragStateRef = useRef<{
    pointerId: number;
    startClientX: number;
    startClientY: number;
    startPanX: number;
    startPanY: number;
    moved: boolean;
  } | null>(null);
  const suppressNodeClickRef = useRef(false);

  // Reset viewParentId if parent disappears on branch switch
  useEffect(() => {
    if (viewParentId && !locationById.has(viewParentId)) {
      setViewParentId(null);
    }
  }, [viewParentId, locationById]);

  // Reset zoom/pan when switching map hierarchy levels
  useEffect(() => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  }, [viewParentId]);

  // Auto-follow current node whenever page flips or character moves change `resolvedCurrentNode?.id`
  useEffect(() => {
    const nextCurrentId = resolvedCurrentNode?.id ?? null;
    if (prevCurrentNodeIdRef.current === nextCurrentId) {
      return;
    }
    prevCurrentNodeIdRef.current = nextCurrentId;
    if (!resolvedCurrentNode) return;

    const currentViewParent = viewParentIdRef.current;
    const validParentId =
      resolvedCurrentNode.parentId && locationById.has(resolvedCurrentNode.parentId)
        ? resolvedCurrentNode.parentId
        : null;

    if (currentViewParent !== null) {
      // Currently drilled into an indoor view: follow into the new node's parent (or root if top-level)
      if (validParentId !== currentViewParent) {
        setViewParentId(validParentId);
      }
      setSelectedId(resolvedCurrentNode.id);
      return;
    }

    // In region/overview: select the top-level node containing the current location
    let topNode: TheaterUniversalLocationNode = resolvedCurrentNode;
    const seen = new Set<string>();
    while (topNode.parentId && locationById.has(topNode.parentId) && !seen.has(topNode.id)) {
      seen.add(topNode.id);
      const parent = locationById.get(topNode.parentId);
      if (!parent) break;
      topNode = parent;
    }
    setSelectedId(topNode.id);
  }, [resolvedCurrentNode, locationById]);

  const visibleNodes = useMemo(() => {
    if (viewParentId) {
      return childrenByParent.get(viewParentId) ?? [];
    }
    return locations.filter((loc) => !loc.parentId || !locationById.has(loc.parentId));
  }, [viewParentId, childrenByParent, locations, locationById]);

  // Helper: check if candidateId is the current location or an ancestor of the current location
  const isNodeOrDescendantCurrent = useMemo(() => {
    const ancestorSet = new Set<string>();
    let cur = resolvedCurrentNode;
    const seen = new Set<string>();
    while (cur && !seen.has(cur.id)) {
      seen.add(cur.id);
      ancestorSet.add(cur.id);
      cur = cur.parentId ? locationById.get(cur.parentId) ?? null : null;
    }
    return (id: string) => ancestorSet.has(id);
  }, [resolvedCurrentNode, locationById]);

  // Roll up characters stationed at a node (and its descendant rooms when in region view)
  const charactersByVisibleNode = useMemo(() => {
    const map = new Map<string, TheaterUniversalCharacterState[]>();
    const visibleSet = new Set(visibleNodes.map((n) => n.id));
    const resolveToVisibleId = (locId?: string | null, locName?: string | null): string | null => {
      let cur: TheaterUniversalLocationNode | undefined =
        (locId ? locationById.get(locId) : undefined) ??
        (locName ? locations.find((l) => l.name.trim() === locName.trim()) : undefined);
      const seen = new Set<string>();
      while (cur && !seen.has(cur.id)) {
        seen.add(cur.id);
        if (visibleSet.has(cur.id)) return cur.id;
        cur = cur.parentId ? locationById.get(cur.parentId) : undefined;
      }
      return null;
    };

    for (const ch of characters) {
      const targetId =
        resolveToVisibleId(ch.locationId, ch.locationName) ??
        (ch.present && resolvedCurrentNode
          ? resolveToVisibleId(resolvedCurrentNode.id, resolvedCurrentNode.name)
          : null);
      if (!targetId) continue;
      const list = map.get(targetId) ?? [];
      list.push(ch);
      map.set(targetId, list);
    }
    return map;
  }, [characters, visibleNodes, locationById, locations, resolvedCurrentNode]);

  // Keep selectedId pointing to a valid visible node
  useEffect(() => {
    if (visibleNodes.length === 0) {
      setSelectedId(null);
      return;
    }
    if (selectedId && visibleNodes.some((n) => n.id === selectedId)) {
      return;
    }
    const activeVisible =
      visibleNodes.find((n) => isNodeOrDescendantCurrent(n.id)) ?? visibleNodes[0];
    setSelectedId(activeVisible?.id ?? null);
  }, [visibleNodes, selectedId, isNodeOrDescendantCurrent]);

  const anchorVisibleId = useMemo(() => {
    const hit = visibleNodes.find((n) => isNodeOrDescendantCurrent(n.id));
    return hit?.id ?? visibleNodes[0]?.id ?? null;
  }, [visibleNodes, isNodeOrDescendantCurrent]);

  const layout = useMemo(
    () => computeDeterministicLayout(visibleNodes, anchorVisibleId),
    [visibleNodes, anchorVisibleId],
  );
  const positionedNodes = layout.nodes;
  const baseViewBoxHeight = layout.height;

  const clampPan = useCallback(
    (nextX: number, nextY: number) => {
      const maxPanX = BASE_VIEWBOX_WIDTH * 0.6;
      const maxPanY = baseViewBoxHeight * 0.6;
      return {
        x: Math.max(-maxPanX, Math.min(maxPanX, nextX)),
        y: Math.max(-maxPanY, Math.min(maxPanY, nextY)),
      };
    },
    [baseViewBoxHeight],
  );

  const handleZoomBy = useCallback((factor: number) => {
    setZoom((prev) =>
      Math.max(MIN_MAP_ZOOM, Math.min(MAX_MAP_ZOOM, Number((prev * factor).toFixed(3)))),
    );
  }, []);

  const handleResetView = useCallback(() => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  }, []);

  // Ctrl/Cmd + Wheel zoom on SVG container (non-passive so browser page zoom is suppressed cleanly)
  useEffect(() => {
    const el = svgContainerRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
      handleZoomBy(factor);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      el.removeEventListener("wheel", onWheel);
    };
  }, [handleZoomBy]);

  const viewBoxWidth = BASE_VIEWBOX_WIDTH / zoom;
  const viewBoxHeight = baseViewBoxHeight / zoom;
  const viewBoxX = (BASE_VIEWBOX_WIDTH - viewBoxWidth) / 2 - pan.x;
  const viewBoxY = (baseViewBoxHeight - viewBoxHeight) / 2 - pan.y;
  const isViewTransformed = zoom !== 1 || pan.x !== 0 || pan.y !== 0;

  const handleSvgPointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0) return;
    dragStateRef.current = {
      pointerId: e.pointerId,
      startClientX: e.clientX,
      startClientY: e.clientY,
      startPanX: pan.x,
      startPanY: pan.y,
      moved: false,
    };
  };

  const handleSvgPointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    const drag = dragStateRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    const dxPx = e.clientX - drag.startClientX;
    const dyPx = e.clientY - drag.startClientY;
    if (!drag.moved) {
      if (Math.hypot(dxPx, dyPx) < 4) return;
      drag.moved = true;
      setIsDragging(true);
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch {
        // Ignore pointer capture error on synthetic/unsupported pointers
      }
    }
    const rect = svgRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) return;
    const dxUnits = (dxPx / rect.width) * viewBoxWidth;
    const dyUnits = (dyPx / rect.height) * viewBoxHeight;
    setPan(clampPan(drag.startPanX + dxUnits, drag.startPanY + dyUnits));
  };

  const finishSvgPointerDrag = (e: React.PointerEvent<SVGSVGElement>) => {
    const drag = dragStateRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    if (drag.moved) {
      suppressNodeClickRef.current = true;
      window.setTimeout(() => {
        suppressNodeClickRef.current = false;
      }, 0);
      try {
        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
          e.currentTarget.releasePointerCapture(e.pointerId);
        }
      } catch {
        // Ignore release errors
      }
    }
    dragStateRef.current = null;
    setIsDragging(false);
  };

  const positionedById = useMemo(
    () => new Map(positionedNodes.map((p) => [p.node.id, p])),
    [positionedNodes],
  );

  // Deduplicated undirected edges among visible nodes
  const visibleEdges = useMemo(() => {
    const visibleSet = new Set(visibleNodes.map((n) => n.id));
    const pairKeys = new Set<string>();
    const edges: Array<{ from: PositionedNode; to: PositionedNode; active: boolean }> = [];

    for (const p of positionedNodes) {
      for (const targetId of p.node.connectedTo ?? []) {
        if (!visibleSet.has(targetId) || targetId === p.node.id) continue;
        const key = p.node.id < targetId ? `${p.node.id}::${targetId}` : `${targetId}::${p.node.id}`;
        if (pairKeys.has(key)) continue;
        pairKeys.add(key);
        const target = positionedById.get(targetId);
        if (!target) continue;
        const active =
          isNodeOrDescendantCurrent(p.node.id) || isNodeOrDescendantCurrent(target.node.id);
        edges.push({ from: p, to: target, active });
      }
    }
    return edges;
  }, [visibleNodes, positionedNodes, positionedById, isNodeOrDescendantCurrent]);

  // Breadcrumb chain when drilled into an indoor level
  const breadcrumbChain = useMemo(() => {
    const chain: TheaterUniversalLocationNode[] = [];
    let curId = viewParentId;
    const seen = new Set<string>();
    while (curId && !seen.has(curId)) {
      seen.add(curId);
      const node = locationById.get(curId);
      if (!node) break;
      chain.unshift(node);
      curId = node.parentId ?? null;
    }
    return chain;
  }, [viewParentId, locationById]);

  const selectedNode = useMemo(
    () => (selectedId ? locationById.get(selectedId) ?? null : null),
    [selectedId, locationById],
  );

  const selectedChildren = useMemo(
    () => (selectedNode ? childrenByParent.get(selectedNode.id) ?? [] : []),
    [selectedNode, childrenByParent],
  );

  const selectedCharacters = useMemo(() => {
    if (!selectedNode) return [];
    const direct = characters.filter(
      (c) =>
        c.locationId === selectedNode.id ||
        (c.locationName && c.locationName.trim() === selectedNode.name.trim()) ||
        (c.present && resolvedCurrentNode?.id === selectedNode.id),
    );
    if (direct.length > 0) return direct;
    return charactersByVisibleNode.get(selectedNode.id) ?? [];
  }, [selectedNode, characters, resolvedCurrentNode, charactersByVisibleNode]);

  const customBgUrl = useMemo(() => resolveMapImageUrl(customMapImagePath), [customMapImagePath]);
  const patternId = useMemo(
    () => `univ-map-pat-${theme}-${isDarkSurface ? "dark" : "light"}`,
    [theme, isDarkSurface],
  );

  const handleSelect = (node: TheaterUniversalLocationNode) => {
    if (suppressNodeClickRef.current) return;
    setSelectedId(node.id);
    onSelectLocation?.(node);
  };

  const handleDrillInto = (parent: TheaterUniversalLocationNode) => {
    const kids = childrenByParent.get(parent.id);
    if (!kids || kids.length === 0) return;
    setViewParentId(parent.id);
    const activeKid = kids.find((k) => isNodeOrDescendantCurrent(k.id)) ?? kids[0];
    setSelectedId(activeKid.id);
  };

  const canJumpToCurrentIndoor = Boolean(
    resolvedCurrentNode?.parentId &&
      locationById.has(resolvedCurrentNode.parentId) &&
      viewParentId !== resolvedCurrentNode.parentId,
  );

  if (locations.length === 0) {
    return (
      <div
        data-testid="universal-interactive-map"
        className={`rounded-xl border p-5 text-center ${palette.cardClass} ${className}`}
      >
        <div className="mx-auto mb-2 flex h-9 w-9 items-center justify-center rounded-full border border-current/15 opacity-75">
          <MapIcon className="h-4 w-4" />
        </div>
        <p className="text-[13px] font-medium">尚未建立世界与室内地图档案</p>
        <p className="mt-1 text-[12px] opacity-70">
          点击右上角「更新」推演当前幕后，将自动绘制区域拓扑与建筑室内平面。
        </p>
      </div>
    );
  }

  return (
    <div
      data-testid="universal-interactive-map"
      className={`space-y-2.5 ${className}`}
    >
      {/* Top two-level breadcrumb bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 text-[12px]">
        <div className="flex min-w-0 flex-wrap items-center gap-1">
          <button
            type="button"
            onClick={() => setViewParentId(null)}
            className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2 py-1 text-[12px] font-medium transition-colors ${
              viewParentId === null ? palette.buttonAccentClass : palette.buttonClass
            }`}
          >
            <CompassIcon className="h-3.5 w-3.5" />
            <span>世界/区域总览</span>
          </button>

          {breadcrumbChain.map((crumb, idx) => {
            const isLast = idx === breadcrumbChain.length - 1;
            return (
              <React.Fragment key={crumb.id}>
                <ChevronRightIcon className="h-3.5 w-3.5 opacity-45" />
                <button
                  type="button"
                  onClick={() => setViewParentId(crumb.id)}
                  className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2 py-1 text-[12px] font-medium transition-colors ${
                    isLast ? palette.buttonAccentClass : palette.buttonClass
                  }`}
                >
                  <HomeIcon className="h-3.5 w-3.5" />
                  <span className="max-w-[180px] truncate">室内平面：{crumb.name}</span>
                </button>
              </React.Fragment>
            );
          })}
        </div>

        <div className="flex items-center gap-1.5">
          {viewParentId !== null && (
            <button
              type="button"
              onClick={() => {
                const currentParent = locationById.get(viewParentId);
                setViewParentId(currentParent?.parentId ?? null);
              }}
              className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2 py-1 text-[11.5px] transition-colors ${palette.buttonClass}`}
            >
              <ChevronLeftIcon className="h-3.5 w-3.5" />
              <span>返回上级</span>
            </button>
          )}
          {canJumpToCurrentIndoor && resolvedCurrentNode?.parentId && (
            <button
              type="button"
              onClick={() => {
                setViewParentId(resolvedCurrentNode.parentId ?? null);
                setSelectedId(resolvedCurrentNode.id);
              }}
              className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2 py-1 text-[11.5px] transition-colors ${palette.buttonAccentClass}`}
            >
              <MapPinIcon className="h-3.5 w-3.5" />
              <span>当前室内：{resolvedCurrentNode.name}</span>
            </button>
          )}
        </div>
      </div>

      {/* Interactive SVG Canvas */}
      <div
        ref={svgContainerRef}
        className={`relative overflow-hidden rounded-xl border ${palette.cardClass}`}
        style={{ backgroundColor: palette.svgBg }}
      >
        <svg
          ref={svgRef}
          viewBox={`${viewBoxX.toFixed(1)} ${viewBoxY.toFixed(1)} ${viewBoxWidth.toFixed(1)} ${viewBoxHeight.toFixed(1)}`}
          className={`block w-full select-none touch-none ${
            baseViewBoxHeight > BASE_VIEWBOX_HEIGHT ? "h-[300px]" : "h-[260px]"
          } ${isDragging ? "cursor-grabbing" : "cursor-grab"}`}
          onPointerDown={handleSvgPointerDown}
          onPointerMove={handleSvgPointerMove}
          onPointerUp={finishSvgPointerDrag}
          onPointerCancel={finishSvgPointerDrag}
          role="img"
          aria-label={
            viewParentId
              ? `室内平面图：${breadcrumbChain[breadcrumbChain.length - 1]?.name ?? ""}`
              : "世界与区域拓扑地图"
          }
        >
          <defs>
            {theme === "modern" && (
              <pattern id={patternId} width="24" height="24" patternUnits="userSpaceOnUse">
                <circle cx="12" cy="12" r="1" fill={palette.svgGrid} />
              </pattern>
            )}
            {theme === "xianxia" && (
              <pattern id={patternId} width="40" height="40" patternUnits="userSpaceOnUse">
                <path
                  d="M 40 0 L 0 0 0 40"
                  fill="none"
                  stroke={palette.svgGrid}
                  strokeWidth="0.7"
                  strokeDasharray="2 4"
                />
              </pattern>
            )}
            {theme === "fantasy" && (
              <pattern id={patternId} width="48" height="48" patternUnits="userSpaceOnUse">
                <circle cx="24" cy="24" r="1" fill={palette.svgGrid} />
                <path
                  d="M 24 20 L 24 28 M 20 24 L 28 24"
                  stroke={palette.svgGrid}
                  strokeWidth="0.6"
                />
              </pattern>
            )}
          </defs>

          {/* Background layer */}
          <rect
            x={-BASE_VIEWBOX_WIDTH}
            y={-baseViewBoxHeight}
            width={BASE_VIEWBOX_WIDTH * 3}
            height={baseViewBoxHeight * 3}
            fill={palette.svgBg}
          />
          {customBgUrl && viewParentId === null && (
            <image
              href={customBgUrl}
              x="0"
              y="0"
              width={BASE_VIEWBOX_WIDTH}
              height={baseViewBoxHeight}
              preserveAspectRatio="xMidYMid slice"
              opacity={isDarkSurface ? 0.22 : 0.18}
            />
          )}
          <rect
            x={-BASE_VIEWBOX_WIDTH}
            y={-baseViewBoxHeight}
            width={BASE_VIEWBOX_WIDTH * 3}
            height={baseViewBoxHeight * 3}
            fill={`url(#${patternId})`}
          />

          {/* Subtle theme decorative backdrop geometry */}
          {theme === "fantasy" && (
            <g opacity="0.35" stroke={palette.svgGrid} fill="none">
              <circle
                cx={BASE_VIEWBOX_WIDTH / 2}
                cy={baseViewBoxHeight / 2}
                r="118"
                strokeDasharray="3 5"
                strokeWidth="1"
              />
              <circle
                cx={BASE_VIEWBOX_WIDTH / 2}
                cy={baseViewBoxHeight / 2}
                r="190"
                strokeDasharray="2 7"
                strokeWidth="0.8"
              />
              <line
                x1="20"
                y1={baseViewBoxHeight / 2}
                x2={BASE_VIEWBOX_WIDTH - 20}
                y2={baseViewBoxHeight / 2}
                strokeWidth="0.6"
              />
              <line
                x1={BASE_VIEWBOX_WIDTH / 2}
                y1="14"
                x2={BASE_VIEWBOX_WIDTH / 2}
                y2={baseViewBoxHeight - 14}
                strokeWidth="0.6"
              />
            </g>
          )}
          {theme === "xianxia" && (
            <g opacity="0.45" stroke={palette.nodeBorderMuted} fill="none" strokeWidth="1.2">
              <path d="M 14 28 L 14 14 L 28 14" />
              <path d="M 652 14 L 666 14 L 666 28" />
              <path d={`M 14 ${baseViewBoxHeight - 28} L 14 ${baseViewBoxHeight - 14} L 28 ${baseViewBoxHeight - 14}`} />
              <path d={`M 652 ${baseViewBoxHeight - 14} L 666 ${baseViewBoxHeight - 14} L 666 ${baseViewBoxHeight - 28}`} />
            </g>
          )}

          {/* Connection edges */}
          <g>
            {visibleEdges.map((edge) => {
              const d = buildEdgePath(edge.from, edge.to, theme);
              const mx = (edge.from.x + edge.to.x) / 2;
              const my = (edge.from.y + edge.to.y) / 2;
              return (
                <g key={`${edge.from.node.id}-${edge.to.node.id}`}>
                  <path
                    d={d}
                    fill="none"
                    stroke={edge.active ? palette.edgeActiveStroke : palette.edgeStroke}
                    strokeWidth={edge.active ? 2 : 1.4}
                    strokeDasharray={
                      theme === "xianxia"
                        ? "6 4"
                        : theme === "fantasy"
                          ? "3 4"
                          : undefined
                    }
                    strokeLinecap="round"
                  />
                  {theme === "fantasy" && (
                    <polygon
                      points={`${mx},${my - 3} ${mx + 3},${my} ${mx},${my + 3} ${mx - 3},${my}`}
                      fill={edge.active ? palette.accentSecondary : palette.accent}
                      opacity="0.7"
                    />
                  )}
                </g>
              );
            })}
          </g>

          {/* Location nodes */}
          <g>
            {positionedNodes.map((pos) => {
              const { node, x, y, w, h } = pos;
              const left = x - w / 2;
              const top = y - h / 2;
              const isCurrent = isNodeOrDescendantCurrent(node.id);
              const isSelected = selectedId === node.id;
              const childCount = (childrenByParent.get(node.id) ?? []).length;
              const stationed = charactersByVisibleNode.get(node.id) ?? [];
              const radius = theme === "xianxia" ? 4 : theme === "fantasy" ? 10 : 8;
              const maxNameChars = w >= 140 ? 9 : w >= 120 ? 8 : 7;

              return (
                <g
                  key={node.id}
                  data-testid={`universal-map-node-${node.id}`}
                  role="button"
                  tabIndex={0}
                  aria-label={`地点：${node.name}`}
                  className="group cursor-pointer outline-none"
                  onClick={() => handleSelect(node)}
                  onDoubleClick={() => {
                    if (childCount > 0) handleDrillInto(node);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      handleSelect(node);
                    }
                  }}
                >
                  <title>{node.name}</title>

                  {/* Visible keyboard :focus-visible highlight ring */}
                  <rect
                    x={left - 4}
                    y={top - 4}
                    width={w + 8}
                    height={h + 8}
                    rx={radius + 3}
                    fill="none"
                    stroke={palette.accent}
                    strokeWidth="2.2"
                    strokeDasharray="4 2"
                    className="pointer-events-none opacity-0 transition-opacity group-focus-visible:opacity-100"
                  />
                  {/* Animated soft halo for current location */}
                  {isCurrent && (
                    <rect
                      x={left - 5}
                      y={top - 5}
                      width={w + 10}
                      height={h + 10}
                      rx={radius + 3}
                      fill={palette.accentSoft}
                      stroke={palette.accent}
                      strokeWidth="1.2"
                      className="animate-pulse"
                    />
                  )}

                  {/* Main card body */}
                  <rect
                    x={left}
                    y={top}
                    width={w}
                    height={h}
                    rx={radius}
                    fill={
                      isCurrent
                        ? palette.nodeFillCurrent
                        : isSelected
                          ? palette.nodeFillSelected
                          : palette.nodeFill
                    }
                    stroke={
                      isCurrent
                        ? palette.accent
                        : isSelected
                          ? palette.accentSecondary
                          : node.visited
                            ? palette.nodeBorder
                            : palette.nodeBorderMuted
                    }
                    strokeWidth={isCurrent || isSelected ? 1.8 : 1.2}
                    strokeDasharray={node.visited ? undefined : "4 3"}
                    opacity={node.visited || isCurrent || isSelected ? 1 : 0.78}
                  />

                  {/* Xianxia inner hairline plaque border */}
                  {theme === "xianxia" && node.visited && (
                    <rect
                      x={left + 3}
                      y={top + 3}
                      width={w - 6}
                      height={h - 6}
                      rx={2}
                      fill="none"
                      stroke={isCurrent ? palette.accent : palette.nodeBorderMuted}
                      strokeWidth="0.6"
                      opacity="0.7"
                    />
                  )}

                  {/* Active location dot */}
                  {isCurrent && (
                    <circle
                      cx={left + 12}
                      cy={top + 16}
                      r={3.5}
                      fill={palette.accent}
                    />
                  )}

                  {/* Location title */}
                  <text
                    x={isCurrent ? left + 20 : left + 11}
                    y={top + 20}
                    fill={palette.textPrimary}
                    fontSize="12"
                    fontWeight={isCurrent || isSelected ? 600 : 500}
                    style={{ fontFamily: "var(--font-sans, system-ui, sans-serif)" }}
                  >
                    {truncateSvgLabel(node.name, maxNameChars)}
                  </text>

                  {/* Kind + child count subline */}
                  <text
                    x={left + 11}
                    y={top + 36}
                    fill={palette.textMuted}
                    fontSize="10"
                    style={{ fontFamily: "var(--font-sans, system-ui, sans-serif)" }}
                  >
                    {formatLocationKind(node.kind)}
                    {!node.visited ? " · 未踏足" : ""}
                    {childCount > 0 ? ` · ${childCount} 室` : ""}
                  </text>

                  {/* Child room drill badge in top-right */}
                  {childCount > 0 && (
                    <g>
                      <rect
                        x={left + w - 24}
                        y={top + 7}
                        width={17}
                        height={14}
                        rx={4}
                        fill={palette.badgeBg}
                      />
                      <text
                        x={left + w - 15.5}
                        y={top + 17}
                        textAnchor="middle"
                        fill={palette.badgeText}
                        fontSize="9.5"
                        fontWeight={600}
                      >
                        +{childCount}
                      </text>
                    </g>
                  )}

                  {/* Stationed character badges anchored along bottom edge */}
                  {stationed.length > 0 && (
                    <g>
                      {stationed.slice(0, 3).map((ch, idx) => {
                        const pillW = 30;
                        const pillH = 15;
                        const gap = 3;
                        const shown = Math.min(3, stationed.length);
                        const hasMore = stationed.length > 3;
                        const totalW =
                          shown * pillW + (shown - 1) * gap + (hasMore ? gap + 22 : 0);
                        const startX = x - totalW / 2 + idx * (pillW + gap);
                        const pillY = top + h - 7;
                        const label = truncateSvgLabel(ch.name, 2);
                        return (
                          <g key={`${node.id}-ch-${ch.id || ch.name}-${idx}`}>
                            <rect
                              x={startX}
                              y={pillY}
                              width={pillW}
                              height={pillH}
                              rx={7.5}
                              fill={palette.nodeFill}
                              stroke={ch.present ? palette.accent : palette.nodeBorder}
                              strokeWidth="1"
                            />
                            <text
                              x={startX + pillW / 2}
                              y={pillY + 10.5}
                              textAnchor="middle"
                              fill={palette.textPrimary}
                              fontSize="8.5"
                              fontWeight={600}
                            >
                              {label}
                            </text>
                          </g>
                        );
                      })}
                      {stationed.length > 3 && (() => {
                        const pillW = 30;
                        const pillH = 15;
                        const gap = 3;
                        const totalW = 3 * pillW + 2 * gap + gap + 22;
                        const startX = x - totalW / 2 + 3 * (pillW + gap);
                        const pillY = top + h - 7;
                        return (
                          <g>
                            <rect
                              x={startX}
                              y={pillY}
                              width={22}
                              height={pillH}
                              rx={7.5}
                              fill={palette.badgeBg}
                              stroke={palette.nodeBorder}
                              strokeWidth="0.9"
                            />
                            <text
                              x={startX + 11}
                              y={pillY + 10.5}
                              textAnchor="middle"
                              fill={palette.badgeText}
                              fontSize="8.5"
                              fontWeight={600}
                            >
                              +{stationed.length - 3}
                            </text>
                          </g>
                        );
                      })()}
                    </g>
                  )}
                </g>
              );
            })}
          </g>
        </svg>

        {/* Floating Zoom / Pan Controls Pill */}
        <div
          data-testid="universal-map-zoom-controls"
          className={`absolute bottom-2.5 right-2.5 z-10 inline-flex items-center gap-0.5 rounded-lg border p-0.5 shadow-sm backdrop-blur-sm ${palette.cardClass}`}
          role="group"
          aria-label="地图缩放与复位"
        >
          <button
            type="button"
            disabled={zoom <= MIN_MAP_ZOOM + 0.001}
            onClick={() => handleZoomBy(1 / MAP_ZOOM_STEP)}
            title="缩小地图（也支持 Ctrl + 滚轮）"
            aria-label="缩小地图"
            className={`inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded border text-[13px] font-medium leading-none transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${palette.buttonClass}`}
          >
            −
          </button>
          <button
            type="button"
            disabled={!isViewTransformed}
            onClick={handleResetView}
            title="复位地图缩放与拖动位置"
            aria-label="复位地图视图"
            className={`inline-flex h-6 cursor-pointer items-center justify-center rounded border px-1.5 text-[11px] font-medium transition-colors disabled:cursor-default disabled:opacity-55 ${palette.buttonClass}`}
          >
            复位
          </button>
          <button
            type="button"
            disabled={zoom >= MAX_MAP_ZOOM - 0.001}
            onClick={() => handleZoomBy(MAP_ZOOM_STEP)}
            title="放大地图（也支持 Ctrl + 滚轮）"
            aria-label="放大地图"
            className={`inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded border transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${palette.buttonClass}`}
          >
            <PlusIcon className="h-3 w-3" />
          </button>
        </div>
      </div>

      {/* Selected location inspection card */}
      {selectedNode && (
        <div
          data-testid="universal-map-inspector"
          className={`rounded-xl border p-3.5 text-[12.5px] ${palette.cardClass}`}
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex min-w-0 flex-wrap items-center gap-1.5">
              <MapPinIcon className="h-3.5 w-3.5 shrink-0 opacity-80" />
              <span className="font-semibold text-[13.5px]">{selectedNode.name}</span>
              <span className={`rounded border px-1.5 py-0.5 text-[11px] ${palette.chipClass}`}>
                {formatLocationKind(selectedNode.kind)}
              </span>
              {isNodeOrDescendantCurrent(selectedNode.id) && (
                <span className={`rounded border px-1.5 py-0.5 text-[11px] font-medium ${palette.buttonAccentClass}`}>
                  当前所在
                </span>
              )}
              {!selectedNode.visited && (
                <span className="rounded border border-current/20 px-1.5 py-0.5 text-[11px] opacity-65">
                  未踏足
                </span>
              )}
            </div>

            {selectedChildren.length > 0 && (
              <button
                type="button"
                data-testid="universal-map-enter-indoor"
                onClick={() => handleDrillInto(selectedNode)}
                className={`inline-flex cursor-pointer items-center gap-1 rounded-md border px-2.5 py-1 text-[12px] font-medium transition-colors ${palette.buttonAccentClass}`}
              >
                <HomeIcon className="h-3.5 w-3.5" />
                <span>进入室内 ({selectedChildren.length})</span>
              </button>
            )}
          </div>

          {selectedNode.persistentDesc?.trim() ? (
            <p className="mt-2 font-serif text-[13px] leading-relaxed opacity-90">
              {selectedNode.persistentDesc}
            </p>
          ) : (
            <p className="mt-2 text-[12px] opacity-60">暂无该地点的持续环境描写。</p>
          )}

          {selectedCharacters.length > 0 && (
            <div className={`mt-2.5 flex flex-wrap items-center gap-1.5 border-t pt-2.5 ${palette.dividerClass}`}>
              <span className="inline-flex items-center gap-1 text-[11.5px] opacity-70">
                <UsersIcon className="h-3.5 w-3.5" />
                <span>驻留人物：</span>
              </span>
              {selectedCharacters.map((ch) => (
                <span
                  key={ch.id || ch.name}
                  className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11.5px] ${palette.chipClass}`}
                >
                  <span
                    className={`h-1.5 w-1.5 rounded-full ${
                      ch.present ? "bg-emerald-500" : "bg-current opacity-40"
                    }`}
                  />
                  <span>{ch.name}</span>
                  {ch.mood ? <span className="opacity-70">· {ch.mood}</span> : null}
                </span>
              ))}
            </div>
          )}

          {selectedNode.persistentDetails && selectedNode.persistentDetails.length > 0 && (
            <div className={`mt-2.5 border-t pt-2.5 ${palette.dividerClass}`}>
              <div className="mb-1.5 text-[11.5px] font-medium opacity-75">留存物件与痕迹</div>
              <ul className="space-y-1 font-serif text-[12.5px] leading-snug opacity-90">
                {selectedNode.persistentDetails.map((detail, idx) => (
                  <li key={`${selectedNode.id}-det-${idx}`} className="flex items-start gap-1.5">
                    <span className="mt-[6px] h-1 w-1 shrink-0 rounded-full bg-current opacity-55" />
                    <span>{detail}</span>
                  </li>
                ))}
              </ul>
            </div>
          )}

          {selectedNode.connectedTo && selectedNode.connectedTo.length > 0 && (
            <div className={`mt-2.5 flex flex-wrap items-center gap-1.5 border-t pt-2.5 ${palette.dividerClass}`}>
              <span className="text-[11.5px] opacity-70">连通地点：</span>
              {selectedNode.connectedTo.map((targetId) => {
                const target = locationById.get(targetId);
                if (!target) return null;
                return (
                  <button
                    key={target.id}
                    type="button"
                    onClick={() => {
                      const targetParent = target.parentId && locationById.has(target.parentId)
                        ? target.parentId
                        : null;
                      if (targetParent !== viewParentId) {
                        setViewParentId(targetParent);
                      }
                      handleSelect(target);
                    }}
                    className={`cursor-pointer rounded-md border px-2 py-0.5 text-[11.5px] transition-colors ${palette.buttonClass}`}
                  >
                    {target.name}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
};
