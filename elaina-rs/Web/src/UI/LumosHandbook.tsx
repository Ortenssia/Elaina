import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { convertFileSrc } from "@tauri-apps/api/core";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import { listenObjectEvents } from "../Service/eventBus";
import { newClientProtocolId } from "../Service/commandBus";
import { lifeActivityLabel, lifeMoodLabel, lifeEnergyLabel } from "../Service/lifeState";
import {
  editHandbook,
  entryDraft,
  flagHandbook,
  illustrateHandbook,
  journeyScenes,
  markJourneyRead,
  readHandbook,
  readInternalMonologue,
  readLifeNarrative,
  type DiaryArtifact,
  type DrawingJob,
  type EntryKind,
  type HandbookDraft,
  type HandbookEntry,
  type HandbookSnapshot,
  type HandbookSource,
  type InternalMonologueSnapshot,
  type JourneyPage,
  type LifeNarrativeSnapshot,
} from "../Service/lumosHandbook";
import "./LumosHandbook.css";

type Chapter = "now" | "memory" | "journey" | "collection";
type MemoryFilter = "all" | "user" | "shared" | "promise" | "starred";

const CHAPTERS: { id: Chapter; numeral: string; label: string; subtitle: string }[] = [
  { id: "now", numeral: "I", label: "此刻", subtitle: "魔导脉动与内心独白" },
  { id: "memory", numeral: "II", label: "记忆", subtitle: "铭记于心的关于你与共同经历" },
  { id: "journey", numeral: "III", label: "见闻", subtitle: "魔女日记、成长印记与旅途片段" },
  { id: "collection", numeral: "IV", label: "藏品", subtitle: "旅途画册、随身行囊与世界注记" },
];

const KINDS: Record<EntryKind, string> = { item: "行囊", memory: "记忆", setting: "设定", place: "地点" };
const GROUPS: Record<string, string> = { shared: "共同经历", user: "关于你", promise: "重要约定" };
const PHASES: Record<string, { latin: string; zh: string }> = {
  Morning: { latin: "DAWN", zh: "晨光初明" },
  Afternoon: { latin: "NOON", zh: "午后微风" },
  Evening: { latin: "DUSK", zh: "暮色流岚" },
  Night: { latin: "STARLIT", zh: "星夜静谧" },
};
const NEEDS: Record<string, string> = {
  Curiosity: "「风里藏着远方的气息，真想去看看未曾见过的风景。」",
  Expression: "「有些只属于此刻的碎碎念，正想说给你听。」",
  Connection: "「旅途虽长，此刻只想安静陪你多聊一会儿。」",
  Rest: "「魔力稍显疲倦，不如寻一处安静的窗边歇息片刻。」",
};
const MONOLOGUE_KIND_LABEL: Record<string, string> = {
  reflection: "自省",
  observation: "观察",
  desire: "念头",
  worry: "牵挂",
  curiosity: "好奇",
  memory_trigger: "记忆涟漪",
};

const bondTierLabel = (intimacy: number) => {
  if (intimacy >= 85) return "宿命同行者";
  if (intimacy >= 65) return "心意相通";
  if (intimacy >= 45) return "旅途挚友";
  if (intimacy >= 25) return "初识旅伴";
  return "擦肩旅人";
};

const formatDate = (value?: string) => {
  if (!value) return "";
  const time = new Date(value);
  return Number.isNaN(time.valueOf())
    ? value
    : time.toLocaleString("zh-CN", { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
};

const formatAway = (from: string, to: string) => {
  const hours = (Date.parse(to) - Date.parse(from)) / 3_600_000;
  if (!Number.isFinite(hours) || hours <= 0) return "";
  return hours >= 48 ? `别离约 ${Math.round(hours / 24)} 日` : `别离约 ${Math.max(1, Math.round(hours))} 小时`;
};

const emptyDraft = (kind: EntryKind): HandbookDraft => ({
  id: "",
  kind,
  title: "",
  body: "",
  group: "shared",
  quantity: 1,
  links: [],
  source_ref: null,
});

const mapExternalPage = (page?: string): Chapter => {
  if (page === "memory") return "memory";
  if (page === "journey") return "journey";
  if (page === "item" || page === "setting" || page === "collection") return "collection";
  return "now";
};

/* ---------- panel geometry: move, resize, remember ---------- */
type Geometry = { left: number; top: number; width: number; height: number };
type Drag = { mode: "move" | "n" | "e" | "s" | "w" | "se" | "sw"; x: number; y: number; start: Geometry };
const GEOMETRY_KEY = "elaina.lumosHandbook.geometry.v2";
const MIN_W = 380;
const MIN_H = 440;
const EDGE = 8;

const clampGeometry = (g: Geometry, vw: number, vh: number): Geometry => {
  const width = Math.round(Math.min(Math.max(g.width, Math.min(MIN_W, vw - 2 * EDGE)), vw - 2 * EDGE));
  const height = Math.round(Math.min(Math.max(g.height, Math.min(MIN_H, vh - 2 * EDGE)), vh - 2 * EDGE));
  return {
    width,
    height,
    left: Math.round(Math.min(Math.max(g.left, EDGE), vw - width - EDGE)),
    top: Math.round(Math.min(Math.max(g.top, EDGE), vh - height - EDGE)),
  };
};

const loadGeometry = (): Geometry | null => {
  try {
    const value = JSON.parse(window.localStorage.getItem(GEOMETRY_KEY) ?? "null");
    return value && ["left", "top", "width", "height"].every(key => Number.isFinite(value[key])) ? value : null;
  } catch {
    return null;
  }
};

const saveGeometry = (value: Geometry | null) => {
  try {
    if (value) window.localStorage.setItem(GEOMETRY_KEY, JSON.stringify(value));
    else window.localStorage.removeItem(GEOMETRY_KEY);
  } catch {
    /* storage unavailable */
  }
};

const CURSORS: Record<Drag["mode"], string> = {
  move: "grabbing",
  n: "ns-resize",
  s: "ns-resize",
  e: "ew-resize",
  w: "ew-resize",
  se: "nwse-resize",
  sw: "nesw-resize",
};

const Glyph = ({ name }: { name: Chapter | "seal" }) => {
  const paths: Record<string, ReactNode> = {
    now: <><circle cx="12" cy="12" r="4" /><path d="M12 2.5v2.4M12 19.1v2.4M2.5 12h2.4M19.1 12h2.4M5.4 5.4l1.7 1.7M16.9 16.9l1.7 1.7M5.4 18.6l1.7-1.7M16.9 7.1l1.7-1.7" /></>,
    memory: <path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z" />,
    journey: <><path d="M4 19c3-1 4-4 7-4s4 3 9 1" /><path d="M8.5 9.5 12 3l3.5 6.5" /><path d="M12 3v9" /></>,
    collection: <><rect x="3.5" y="4.5" width="17" height="15" rx="2.5" /><circle cx="9" cy="9.5" r="1.5" /><path d="M4.5 17.5 9.5 13l3.5 3 2.5-2 4 3.5" /></>,
    seal: <path d="M12 3.2l2.1 5 5.4.4-4.1 3.5 1.3 5.3L12 14.6l-4.7 2.8 1.3-5.3-4.1-3.5 5.4-.4z" />,
  };
  return <svg className="lh-glyph" viewBox="0 0 24 24" aria-hidden="true" focusable="false">{paths[name]}</svg>;
};

export default function LumosHandbook({
  open,
  onClose,
  anchor,
  request,
  intimacy,
  onAskAbout,
}: {
  open: boolean;
  onClose: () => void;
  anchor?: { left: number; right: number; top: number };
  request?: { page?: string; journeyId?: string; seq: number };
  intimacy?: number;
  onAskAbout?: (prompt: string) => void;
}) {
  const [snapshot, setSnapshot] = useState<HandbookSnapshot | null>(null);
  const [monologues, setMonologues] = useState<InternalMonologueSnapshot | null>(null);
  const [narrative, setNarrative] = useState<LifeNarrativeSnapshot | null>(null);
  const [chapter, setChapter] = useState<Chapter>("now");
  const [expanded, setExpanded] = useState(false);
  const [selectedEntryId, setSelectedEntryId] = useState<string | null>(null);
  const [selectedStoryKey, setSelectedStoryKey] = useState<string | null>(null);
  const [editor, setEditor] = useState<{ draft: HandbookDraft; revision: number; character: string } | null>(null);
  const [memoryFilter, setMemoryFilter] = useState<MemoryFilter>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [showArchived, setShowArchived] = useState(false);
  const [imagePrompt, setImagePrompt] = useState<string | null>(null);
  const [imageRequest, setImageRequest] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(false);
  const [geometry, setGeometry] = useState<Geometry | null>(loadGeometry);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [viewport, setViewport] = useState({ width: window.innerWidth, height: window.innerHeight });

  const requestSequence = useRef(0);
  const mutation = useRef(false);
  const region = useRef<HTMLDivElement>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;

  const refresh = useCallback(async () => {
    const sequence = ++requestSequence.current;
    setLoading(true);
    try {
      const [bookRes, monoRes, narRes] = await Promise.allSettled([
        readHandbook(),
        readInternalMonologue(14),
        readLifeNarrative(),
      ]);
      if (sequence !== requestSequence.current) return;
      if (bookRes.status === "fulfilled") {
        setSnapshot(bookRes.value);
      } else {
        setError(String(bookRes.reason));
      }
      if (monoRes.status === "fulfilled") setMonologues(monoRes.value);
      if (narRes.status === "fulfilled") setNarrative(narRes.value);
    } catch (reason) {
      if (sequence === requestSequence.current) setError(String(reason));
    } finally {
      if (sequence === requestSequence.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    void refresh();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listenObjectEvents(event => {
      const payload = event.payload as { event?: string; error?: string } | undefined;
      if (disposed || event.source !== "runtime.elaina" || !payload?.event?.startsWith("handbook_")) return;
      if (payload.error) setError(payload.error);
      void refresh();
    })
      .then(cleanup => {
        if (disposed) cleanup();
        else unlisten = cleanup;
      })
      .catch(reason => setError(String(reason)));
    const interval = window.setInterval(() => {
      if (!document.hidden) void refresh();
    }, 15000);
    return () => {
      disposed = true;
      requestSequence.current++;
      unlisten?.();
      window.clearInterval(interval);
    };
  }, [open, refresh]);

  useEffect(() => {
    if (!open) return;
    const previous = document.activeElement as HTMLElement | null;
    region.current?.focus();
    const dismiss = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        closeRef.current();
      }
    };
    const resize = () => setViewport({ width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("keydown", dismiss, true);
    window.addEventListener("resize", resize);
    return () => {
      window.removeEventListener("keydown", dismiss, true);
      window.removeEventListener("resize", resize);
      previous?.focus({ preventScroll: true });
      setDrag(null);
    };
  }, [open]);

  useEffect(() => {
    if (!request) return;
    setChapter(mapExternalPage(request.page));
    setSelectedEntryId(null);
    setEditor(null);
    if (request.journeyId) {
      setSelectedStoryKey(`journey:${request.journeyId}`);
    }
  }, [request]);

  const doc = snapshot?.document;
  const entries = doc?.entries ?? [];
  const journeys = (doc?.journeys ?? []).slice().reverse();
  const unreadJourneys = journeys.filter(item => !item.read_at);
  const allDrawings = (doc?.drawings ?? []).slice().reverse();
  const pendingDrawing = allDrawings.some(job => job.status === "running");
  const scopedEditor = editor && editor.character === doc?.character_id ? editor : null;

  const navigate = (next: Chapter) => {
    setChapter(next);
    setSelectedEntryId(null);
    setEditor(null);
    setImagePrompt(null);
    setImageRequest(null);
    setSearchQuery("");
  };

  const run = async (action: () => Promise<void>) => {
    if (mutation.current) return;
    mutation.current = true;
    setBusy(true);
    setError("");
    try {
      await action();
    } catch (reason) {
      setError(String(reason));
    } finally {
      mutation.current = false;
      setBusy(false);
    }
  };

  const beginEdit = (draft: HandbookDraft) => {
    if (!doc) return;
    setEditor({ draft, revision: doc.revision, character: doc.character_id });
    setImagePrompt(null);
  };

  const starSource = (source: HandbookSource) =>
    run(async () => {
      if (!doc) return;
      const draft: HandbookDraft = {
        ...emptyDraft("memory"),
        title: (source.title || source.body).slice(0, 40),
        body: source.body.slice(0, 6000),
        group: source.group || "shared",
        source_ref: source.id,
      };
      const next = await editHandbook(doc.character_id, doc.revision, draft);
      setSnapshot(next);
    });

  const setFlag = (entry: HandbookEntry, flag: "locked" | "archived", value: boolean) =>
    run(async () => {
      if (!doc) return;
      setSnapshot(await flagHandbook(doc.character_id, doc.revision, entry.id, flag, value));
    });

  const markAllJourneysRead = () =>
    run(async () => {
      if (!doc || unreadJourneys.length === 0) return;
      await Promise.allSettled(unreadJourneys.map(item => markJourneyRead(doc.character_id, item.id)));
      await refresh();
    });

  const openJourneyItem = (item: JourneyPage) => {
    setSelectedStoryKey(`journey:${item.id}`);
    if (!item.read_at && doc) {
      void markJourneyRead(doc.character_id, item.id)
        .then(() => refresh())
        .catch(() => {});
    }
  };

  const askElaina = (promptText: string) => {
    if (!onAskAbout) return;
    onClose();
    onAskAbout(promptText);
  };

  /* geometry */
  const vw = viewport.width;
  const vh = viewport.height;
  const narrow = vw < 520;
  const sideWidth = Math.min(540, vw - 36);
  const sideHeight = Math.min(760, vh - 64);
  const placed: Geometry = narrow
    ? { left: 12, top: 12, width: vw - 24, height: vh - 24 }
    : geometry
      ? clampGeometry(geometry, vw, vh)
      : expanded
        ? (() => {
            const width = Math.min(980, vw - 40);
            const height = Math.min(820, vh - 64);
            return { left: Math.round((vw - width) / 2), top: 32, width, height };
          })()
        : anchor
          ? {
              left:
                anchor.left - sideWidth - 20 >= 16
                  ? anchor.left - sideWidth - 20
                  : anchor.right + sideWidth + 36 <= vw
                    ? anchor.right + 20
                    : Math.max(16, Math.round((vw - sideWidth) / 2)),
              top: Math.max(16, Math.min(anchor.top, vh - sideHeight - 16)),
              width: sideWidth,
              height: sideHeight,
            }
          : { left: 28, top: 32, width: sideWidth, height: sideHeight };

  const beginDrag = (mode: Drag["mode"]) => (event: ReactPointerEvent<HTMLElement>) => {
    if (event.button !== 0 || narrow) return;
    if (mode === "move" && (event.target as HTMLElement).closest("button, input, select, textarea, a")) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    setDrag({ mode, x: event.clientX, y: event.clientY, start: placed });
  };

  const moveDrag = (event: ReactPointerEvent<HTMLElement>) => {
    if (!drag) return;
    const dx = event.clientX - drag.x;
    const dy = event.clientY - drag.y;
    const s = drag.start;
    let next: Geometry = { ...s };
    if (drag.mode === "move") next = { ...s, left: s.left + dx, top: s.top + dy };
    if (drag.mode === "e" || drag.mode === "se") next.width = s.width + dx;
    if (drag.mode === "s" || drag.mode === "se" || drag.mode === "sw") next.height = s.height + dy;
    if (drag.mode === "n") {
      next.top = s.top + dy;
      next.height = s.height - dy;
    }
    if (drag.mode === "w" || drag.mode === "sw") {
      const width = Math.max(Math.min(MIN_W, vw - 2 * EDGE), s.width - dx);
      next.left = s.left + s.width - width;
      next.width = width;
    }
    setGeometry(clampGeometry(next, vw, vh));
    setExpanded(false);
  };

  const endDrag = (event: ReactPointerEvent<HTMLElement>) => {
    if (!drag) return;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    setDrag(null);
    setGeometry(value => {
      saveGeometry(value);
      return value;
    });
  };

  const nudge = (event: React.KeyboardEvent<HTMLButtonElement>) => {
    const step = event.shiftKey ? 64 : 16;
    const delta = { ArrowRight: [step, 0], ArrowLeft: [-step, 0], ArrowDown: [0, step], ArrowUp: [0, -step] }[event.key];
    if (!delta) return;
    event.preventDefault();
    event.stopPropagation();
    const next = clampGeometry({ ...placed, width: placed.width + delta[0], height: placed.height + delta[1] }, vw, vh);
    setGeometry(next);
    saveGeometry(next);
    setExpanded(false);
  };

  const resetGeometry = () => {
    setGeometry(null);
    saveGeometry(null);
    setExpanded(false);
  };

  const dragHandlers = (mode: Drag["mode"]) => ({
    onPointerDown: beginDrag(mode),
    onPointerMove: moveDrag,
    onPointerUp: endDrag,
    onPointerCancel: endDrag,
  });

  if (!open) return null;

  const life = snapshot?.life;
  const currentState = life?.companion_state;
  const phaseKey =
    life?.time.phase ??
    (() => {
      const hour = life?.time.local_hour ?? new Date().getHours();
      return hour >= 6 && hour < 10 ? "Morning" : hour >= 10 && hour < 16 ? "Afternoon" : hour >= 16 && hour < 21 ? "Evening" : "Night";
    })();
  const phaseMeta = PHASES[phaseKey] ?? { latin: "CHRONICLE", zh: life?.time.phase_description ?? "此刻" };
  const energyLevel = Math.max(0, Math.min(1, currentState?.energy_level ?? life?.energy.level ?? 0));
  const recentMonologues = (monologues?.entries ?? []).slice().reverse().slice(0, 8);
  const diaries: DiaryArtifact[] = narrative?.diaries ?? [];
  const growthMarkers = (narrative?.growth_markers ?? []).slice().reverse();

  // Unified Memory list: curated handbook memories + uncurated live Memora sources
  const activeMemories = entries.filter(e => e.kind === "memory" && !e.archived);
  const liveSources = (snapshot?.sources ?? []).filter(s => !s.curated);
  const q = searchQuery.trim().toLowerCase();

  type MemoryFeedItem =
    | { kind: "curated"; id: string; group: string; title: string; body: string; at: string; entry: HandbookEntry }
    | { kind: "memora"; id: string; group: string; title: string; body: string; at: string; source: HandbookSource };

  const memoryFeed: MemoryFeedItem[] = [
    ...activeMemories.map(entry => ({
      kind: "curated" as const,
      id: `entry:${entry.id}`,
      group: entry.group || "shared",
      title: entry.title,
      body: entry.body,
      at: entry.updated_at,
      entry,
    })),
    ...liveSources.map(source => ({
      kind: "memora" as const,
      id: `source:${source.id}`,
      group: source.group || "shared",
      title: source.title || source.label,
      body: source.body,
      at: source.at,
      source,
    })),
  ].filter(item => {
    if (memoryFilter === "starred" && item.kind !== "curated") return false;
    if (["user", "shared", "promise"].includes(memoryFilter) && item.group !== memoryFilter) return false;
    if (q && !`${item.title} ${item.body}`.toLowerCase().includes(q)) return false;
    return true;
  });

  // Unified Story timeline (Diaries + Offline Journeys)
  type StoryItem =
    | { kind: "diary"; key: string; title: string; subtitle: string; body: string; at: string; diary: DiaryArtifact }
    | { kind: "journey"; key: string; title: string; subtitle: string; body: string; at: string; unread: boolean; journey: JourneyPage };

  const storyFeed: StoryItem[] = [
    ...diaries.map((diary, idx) => ({
      kind: "diary" as const,
      key: `diary:${diary.id ?? idx}`,
      title: diary.title || `魔女日记 · ${formatDate(diary.created_at ?? diary.date) || `#${idx + 1}`}`,
      subtitle: "伊蕾娜亲笔日记",
      body: diary.body || diary.content || diary.summary || "",
      at: diary.created_at ?? diary.date ?? "",
      diary,
    })),
    ...journeys.map(journey => ({
      kind: "journey" as const,
      key: `journey:${journey.id}`,
      title: journey.premise,
      subtitle: `${journey.scene_label} · ${formatAway(journey.last_observed_at, journey.resumed_at) || "旅途片段"}`,
      body: journey.lingering_thought,
      at: journey.resumed_at,
      unread: !journey.read_at,
      journey,
    })),
  ];

  const activeStory = storyFeed.find(item => item.key === selectedStoryKey) ?? storyFeed[0] ?? null;

  // Collection entries (items, settings, places)
  const collectionEntries = entries.filter(
    e =>
      e.archived === showArchived &&
      ["item", "setting", "place"].includes(e.kind) &&
      (!q || `${e.title} ${e.body}`.toLowerCase().includes(q)),
  );
  const archivedCollectionCount = entries.filter(e => e.archived && ["item", "setting", "place"].includes(e.kind)).length;
  const selectedEntry = entries.find(e => e.id === selectedEntryId) ?? null;
  const selectedDrawings = allDrawings.filter(job => job.entry_id === selectedEntry?.id);
  const finishedDrawings = allDrawings.filter(job => job.status === "finished" && job.drawing);

  return createPortal(
    <>
      <InteractiveSurface
        regionId="lumos_handbook"
        elementRef={region}
        className={`lumos-handbook ${expanded ? "is-expanded" : ""} ${drag ? "is-dragging" : ""}`}
        style={{ left: placed.left, top: placed.top, width: placed.width, height: placed.height }}
        role="dialog"
        aria-label="灰之魔女手记"
        tabIndex={-1}
        onKeyDown={event => {
          if (event.key === "Escape") {
            event.stopPropagation();
            onClose();
          }
        }}
      >
        <div className="lh-shell">
          <header
            className="lh-header"
            {...dragHandlers("move")}
            onDoubleClick={event => {
              if (!(event.target as HTMLElement).closest("button")) resetGeometry();
            }}
            title={narrow ? undefined : "拖动移动 · 双击复位"}
          >
            <div className="lh-title-block">
              <span className="lh-eyebrow">ASHEN WITCH · LUMOS GRIMOIRE</span>
              <h1>
                灰之魔女手记<span aria-hidden="true">✦</span>
              </h1>
            </div>
            <div className="lh-actions">
              <button
                type="button"
                aria-label="刷新手记"
                title="同步最新记录"
                disabled={busy || loading}
                onClick={() => {
                  setError("");
                  void refresh();
                }}
              >
                ↻
              </button>
              <button
                type="button"
                onClick={() => {
                  setGeometry(null);
                  saveGeometry(null);
                  setExpanded(value => !value);
                }}
                aria-label={expanded ? "收回侧栏" : "展开手记"}
              >
                {expanded ? "收拢" : "展开"}
              </button>
              <button type="button" onClick={onClose} aria-label="合上手记">
                ×
              </button>
            </div>
          </header>

          <div className="lh-body-grid">
            <nav className="lh-tabs" aria-label="手记章节">
              {CHAPTERS.map(item => (
                <button
                  key={item.id}
                  type="button"
                  aria-current={chapter === item.id ? "page" : undefined}
                  onClick={() => navigate(item.id)}
                >
                  <span className="lh-tab-numeral">{item.numeral}</span>
                  <Glyph name={item.id} />
                  <span>{item.label}</span>
                  {item.id === "journey" && unreadJourneys.length > 0 && (
                    <i className="lh-dot" aria-label={`${unreadJourneys.length} 篇未读`} />
                  )}
                </button>
              ))}
            </nav>

            <div className="lh-main">
              <div className="lh-heading">
                <div>
                  <span>{CHAPTERS.find(item => item.id === chapter)?.subtitle}</span>
                  <small>
                    {doc?.character_id ?? "Elaina"} · {loading ? "魔导同步中…" : "本机留存"}
                  </small>
                </div>
                {chapter === "journey" && unreadJourneys.length > 0 && (
                  <button type="button" className="lh-pill-btn" disabled={busy} onClick={() => void markAllJourneysRead()}>
                    全部标为已读 ({unreadJourneys.length})
                  </button>
                )}
              </div>

              {error && (
                <div className="lh-error" role="alert">
                  {error}
                </div>
              )}

              {!snapshot ? (
                <div className="lh-empty">{loading ? "正在翻开灰之魔女的手记…" : "未能读取手记，请点击右上角刷新。"}</div>
              ) : (
                <div className="lh-content">
                  {/* ========== CHAPTER I: NOW & INNER MONOLOGUE ========== */}
                  {chapter === "now" && (
                    <section className="lh-now">
                      <div className="lh-sky" data-phase={phaseKey}>
                        <div className="lh-time">
                          <span className="lh-time-latin">{phaseMeta.latin}</span>
                          <span>· {phaseMeta.zh}</span>
                        </div>
                        <h2>旅途仍在继续</h2>
                        <p className="lh-epigraph">
                          {(life?.needs.dominant && NEEDS[life.needs.dominant]) ??
                            (life?.needs.hint ? `「${life.needs.hint}」` : "「星光落于纸页，记下与你同行的每一程。」")}
                        </p>
                      </div>

                      <div className="lh-state-grid">
                        {typeof intimacy === "number" && (
                          <div className="lh-stat-card lh-stat-card--bond">
                            <small>旅程羁绊</small>
                            <strong className="lh-stat-numeral">{intimacy.toFixed(1)}</strong>
                            <em>{bondTierLabel(intimacy)}</em>
                          </div>
                        )}
                        <div className="lh-stat-card">
                          <small>此刻心境</small>
                          <strong>{life ? lifeMoodLabel(currentState?.mood ?? life.emotion.mood) : "平静"}</strong>
                        </div>
                        <div className="lh-stat-card">
                          <small>当前状态</small>
                          <strong>{lifeActivityLabel(currentState?.activity)}</strong>
                        </div>
                        <div className="lh-stat-card">
                          <small>魔力精力</small>
                          <strong>{life ? lifeEnergyLabel(currentState?.energy_label ?? life.energy.label) : "充沛"}</strong>
                          {life && (
                            <span className="lh-meter" role="img" aria-label={`精力 ${Math.round(energyLevel * 100)}%`}>
                              <span style={{ width: `${energyLevel * 100}%` }} />
                            </span>
                          )}
                        </div>
                      </div>

                      {narrative?.reflection_summary && (
                        <blockquote className="lh-reflection">
                          <span className="lh-reflection-tag">✦ 近期自省</span>
                          <p>{narrative.reflection_summary}</p>
                        </blockquote>
                      )}

                      <div className="lh-section-block">
                        <div className="lh-section-heading">
                          <h3>伊蕾娜的内心独白</h3>
                          <span className="lh-section-en">INNER MONOLOGUE</span>
                        </div>
                        {recentMonologues.length > 0 ? (
                          <div className="lh-monologue-list">
                            {recentMonologues.map(item => (
                              <article key={item.id} className="lh-monologue-card">
                                <header>
                                  <span className="lh-badge">{MONOLOGUE_KIND_LABEL[item.kind] ?? item.kind}</span>
                                  <time>{formatDate(item.created_at)}</time>
                                </header>
                                <p>「{item.thought}」</p>
                                {onAskAbout && (
                                  <button
                                    type="button"
                                    className="lh-inline-link"
                                    onClick={() => askElaina(`你刚才心里在想：「${item.thought.slice(0, 60)}」，怎么突然想到这个啦？`)}
                                  >
                                    聊聊这个念头 →
                                  </button>
                                )}
                              </article>
                            ))}
                          </div>
                        ) : (
                          <p className="lh-empty-inline">
                            她此刻正安静陪伴着你，等相处久一些，心底泛起的碎碎念会自动收进这里。
                          </p>
                        )}
                      </div>

                      <div className="lh-quick-stats">
                        <button type="button" onClick={() => navigate("memory")}>
                          <strong className="lh-stat-numeral">{activeMemories.length + liveSources.length}</strong>
                          <span>铭记的记忆 →</span>
                        </button>
                        <button type="button" onClick={() => navigate("journey")}>
                          <strong className="lh-stat-numeral">{storyFeed.length}</strong>
                          <span>日记与见闻 →</span>
                        </button>
                        <button type="button" onClick={() => navigate("collection")}>
                          <strong className="lh-stat-numeral">{finishedDrawings.length}</strong>
                          <span>珍藏插画 →</span>
                        </button>
                      </div>
                    </section>
                  )}

                  {/* ========== CHAPTER II: MEMORIES (MEMORA AUTO-SURFACED) ========== */}
                  {chapter === "memory" && (
                    <section className="lh-memory-view">
                      <div className="lh-toolbar">
                        <input
                          aria-label="搜索记忆"
                          placeholder="搜索她记住的事、关键词或约定…"
                          value={searchQuery}
                          onChange={e => setSearchQuery(e.target.value)}
                        />
                        <button type="button" className="lh-primary" disabled={busy} onClick={() => beginEdit(emptyDraft("memory"))}>
                          ＋ 记一笔
                        </button>
                      </div>

                      <div className="lh-pill-row" role="tablist" aria-label="记忆分类">
                        {(
                          [
                            ["all", "全部"],
                            ["user", "关于你"],
                            ["shared", "共同经历"],
                            ["promise", "重要约定"],
                            ["starred", "已星标"],
                          ] as const
                        ).map(([id, label]) => (
                          <button
                            key={id}
                            type="button"
                            className={`lh-chip ${memoryFilter === id ? "is-active" : ""}`}
                            onClick={() => setMemoryFilter(id)}
                          >
                            {label}
                          </button>
                        ))}
                      </div>

                      {scopedEditor && scopedEditor.draft.kind === "memory" && (
                        <EntryEditorForm
                          editor={scopedEditor}
                          docRevision={doc?.revision ?? 0}
                          busy={busy}
                          onChange={draft => setEditor({ ...scopedEditor, draft })}
                          onSyncRevision={() => doc && setEditor({ ...scopedEditor, revision: doc.revision })}
                          onCancel={() => setEditor(null)}
                          onSave={() =>
                            void run(async () => {
                              const next = await editHandbook(scopedEditor.character, scopedEditor.revision, scopedEditor.draft);
                              setSnapshot(next);
                              setEditor(null);
                            })
                          }
                        />
                      )}

                      {snapshot.source_error && (
                        <p className="lh-error" role="alert">
                          记忆库读取受限：{snapshot.source_error}
                        </p>
                      )}

                      <div className="lh-memory-grid">
                        {memoryFeed.map(item => (
                          <article
                            key={item.id}
                            className={`lh-memory-card ${item.kind === "curated" ? "is-starred" : ""}`}
                          >
                            <header>
                              <span className="lh-badge">
                                {item.kind === "curated" ? "✦ 星标 · " : ""}
                                {GROUPS[item.group] ?? "记忆"}
                              </span>
                              <time>{formatDate(item.at)}</time>
                            </header>
                            <h4>{item.title}</h4>
                            {item.body && item.body !== item.title && <p>{item.body}</p>}
                            <footer>
                              {item.kind === "memora" ? (
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() => void starSource(item.source)}
                                >
                                  ✦ 星标收藏
                                </button>
                              ) : (
                                <>
                                  <button
                                    type="button"
                                    disabled={busy || item.entry.locked}
                                    onClick={() => beginEdit(entryDraft(item.entry))}
                                  >
                                    修订
                                  </button>
                                  <button
                                    type="button"
                                    disabled={busy}
                                    onClick={() => void setFlag(item.entry, "locked", !item.entry.locked)}
                                  >
                                    {item.entry.locked ? "解锁" : "锁定"}
                                  </button>
                                  <button
                                    type="button"
                                    disabled={busy || item.entry.locked}
                                    onClick={() => void setFlag(item.entry, "archived", true)}
                                  >
                                    收起
                                  </button>
                                </>
                              )}
                              {onAskAbout && (
                                <button
                                  type="button"
                                  className="lh-inline-link"
                                  onClick={() =>
                                    askElaina(`你还记得这件事吗：「${(item.body || item.title).slice(0, 72)}」？`)
                                  }
                                >
                                  聊聊 →
                                </button>
                              )}
                            </footer>
                          </article>
                        ))}
                        {memoryFeed.length === 0 && (
                          <div className="lh-empty">
                            {searchQuery
                              ? "手记里还没有找到匹配的片段。"
                              : "多和伊蕾娜聊聊天，她记住的关于你的细节与共同经历会自动浮现在这里。"}
                          </div>
                        )}
                      </div>
                    </section>
                  )}

                  {/* ========== CHAPTER III: DIARIES, GROWTH & JOURNEYS ========== */}
                  {chapter === "journey" && (
                    <section className="lh-story-view">
                      {growthMarkers.length > 0 && (
                        <div className="lh-growth-strip">
                          <span className="lh-section-en">GROWTH MARKERS · 成长印记</span>
                          <div className="lh-growth-tags">
                            {growthMarkers.slice(0, 8).map(marker => (
                              <span key={marker.id} className="lh-growth-pill" title={formatDate(marker.created_at)}>
                                ✦ {marker.text}
                              </span>
                            ))}
                          </div>
                        </div>
                      )}

                      {storyFeed.length === 0 ? (
                        <div className="lh-empty">
                          随着日复一日的陪伴，伊蕾娜写下的日记与旅途见闻会按时间顺序装订在这里。
                        </div>
                      ) : (
                        <div className="lh-pages">
                          <ol className="lh-timeline" aria-label="日记与见闻时间线">
                            {storyFeed.map(item => (
                              <li key={item.key}>
                                <button
                                  type="button"
                                  className={activeStory?.key === item.key ? "is-selected" : ""}
                                  onClick={() => {
                                    if (item.kind === "journey") openJourneyItem(item.journey);
                                    else setSelectedStoryKey(item.key);
                                  }}
                                >
                                  <small>
                                    {item.kind === "diary" ? "魔女日记" : item.journey.scene_label} · {formatDate(item.at)}
                                  </small>
                                  <strong>{item.title}</strong>
                                  {item.kind === "journey" && item.unread && (
                                    <span className="lh-seal" aria-label="未读">
                                      <Glyph name="seal" />
                                    </span>
                                  )}
                                </button>
                              </li>
                            ))}
                          </ol>

                          <div className="lh-detail">
                            {activeStory?.kind === "journey" ? (
                              <article className="lh-journey">
                                <small className="lh-eyebrow">
                                  {activeStory.journey.scene_label} ·{" "}
                                  {formatAway(activeStory.journey.last_observed_at, activeStory.journey.resumed_at)}
                                </small>
                                <h2>
                                  {formatDate(activeStory.journey.last_observed_at)} —{" "}
                                  {formatDate(activeStory.journey.resumed_at)}
                                </h2>
                                {activeStory.journey.endpoint && (
                                  <p className="lh-muted">
                                    归来时 · {lifeMoodLabel(activeStory.journey.endpoint.mood)} ·{" "}
                                    {lifeEnergyLabel(activeStory.journey.endpoint.energy_label)} ·{" "}
                                    {lifeActivityLabel(activeStory.journey.endpoint.activity)}
                                  </p>
                                )}
                                <p className="lh-body">{activeStory.journey.premise}</p>
                                <ol className="lh-beats">
                                  {journeyScenes(activeStory.journey)
                                    .slice(1, -1)
                                    .map(scene => (
                                      <li key={scene.label}>
                                        <span>{scene.label}</span>
                                        <p>{scene.text}</p>
                                      </li>
                                    ))}
                                </ol>
                                <blockquote className="lh-lingering">
                                  「{activeStory.journey.lingering_thought}」
                                </blockquote>
                                {onAskAbout && (
                                  <button
                                    type="button"
                                    className="lh-primary"
                                    onClick={() =>
                                      askElaina(
                                        `我想听你聊聊手记里的这一段见闻：「${activeStory.journey.premise.slice(0, 80)}」`,
                                      )
                                    }
                                  >
                                    和伊蕾娜聊聊这一篇
                                  </button>
                                )}
                              </article>
                            ) : activeStory?.kind === "diary" ? (
                              <article className="lh-journey">
                                <small className="lh-eyebrow">ELAINA DIARY · {formatDate(activeStory.at)}</small>
                                <h2>{activeStory.title}</h2>
                                <p className="lh-body">{activeStory.body || "（这一页只留下一缕淡淡的墨香。）"}</p>
                                {onAskAbout && activeStory.body && (
                                  <button
                                    type="button"
                                    className="lh-primary"
                                    onClick={() =>
                                      askElaina(`我翻到了你写的那篇日记「${activeStory.title}」，能多和我说说吗？`)
                                    }
                                  >
                                    和伊蕾娜聊聊这篇日记
                                  </button>
                                )}
                              </article>
                            ) : null}
                          </div>
                        </div>
                      )}
                    </section>
                  )}

                  {/* ========== CHAPTER IV: GALLERY, SATCHEL & WORLD NOTES ========== */}
                  {chapter === "collection" && (
                    <section className="lh-collection-view">
                      <div className="lh-section-block">
                        <div className="lh-section-heading">
                          <h3>旅途画册</h3>
                          <span className="lh-section-en">ILLUSTRATIONS · {finishedDrawings.length}</span>
                        </div>
                        {finishedDrawings.length > 0 ? (
                          <div className="lh-gallery-grid">
                            {finishedDrawings.map(job => (
                              <GalleryCard key={job.request_id} job={job} />
                            ))}
                          </div>
                        ) : (
                          <p className="lh-empty-inline">
                            {snapshot.image_model
                              ? "在下方任意藏品或注记中点击「为这一页配图」，画作会收集进这里的画册。"
                              : "在设置的「魔力回路」中配置图像模型后，可以为手记片段绘制专属插画。"}
                          </p>
                        )}
                      </div>

                      <div className="lh-section-block">
                        <div className="lh-section-heading">
                          <h3>随身行囊与世界注记</h3>
                          <div className="lh-actions">
                            {archivedCollectionCount > 0 && (
                              <button
                                type="button"
                                className="lh-pill-btn"
                                onClick={() => {
                                  setShowArchived(v => !v);
                                  setSelectedEntryId(null);
                                }}
                              >
                                {showArchived ? "返回常规" : `已收起 (${archivedCollectionCount})`}
                              </button>
                            )}
                            <button
                              type="button"
                              className="lh-primary"
                              disabled={busy}
                              onClick={() => beginEdit(emptyDraft("item"))}
                            >
                              ＋ 新增藏品
                            </button>
                          </div>
                        </div>

                        {scopedEditor && scopedEditor.draft.kind !== "memory" && (
                          <EntryEditorForm
                            editor={scopedEditor}
                            docRevision={doc?.revision ?? 0}
                            busy={busy}
                            allowKindSwitch
                            onChange={draft => setEditor({ ...scopedEditor, draft })}
                            onSyncRevision={() => doc && setEditor({ ...scopedEditor, revision: doc.revision })}
                            onCancel={() => setEditor(null)}
                            onSave={() =>
                              void run(async () => {
                                const next = await editHandbook(
                                  scopedEditor.character,
                                  scopedEditor.revision,
                                  scopedEditor.draft,
                                );
                                setSnapshot(next);
                                setEditor(null);
                              })
                            }
                          />
                        )}

                        <div className="lh-pages">
                          <div className="lh-list">
                            {collectionEntries.map(entry => (
                              <button
                                key={entry.id}
                                type="button"
                                className={selectedEntry?.id === entry.id ? "is-selected" : ""}
                                onClick={() => {
                                  setSelectedEntryId(entry.id);
                                  setImagePrompt(null);
                                  setImageRequest(null);
                                }}
                              >
                                <small>
                                  {KINDS[entry.kind]}
                                  {entry.locked ? " · 已锁定" : ""}
                                </small>
                                <strong>
                                  {entry.title}
                                  {entry.kind === "item" && <em>×{entry.quantity}</em>}
                                </strong>
                                <p>{entry.body || "点击查看详情或配图"}</p>
                              </button>
                            ))}
                            {collectionEntries.length === 0 && (
                              <div className="lh-empty">
                                还没有记入行囊物品或世界注记，可点击右上角「＋ 新增藏品」留下一件旅途纪念。
                              </div>
                            )}
                          </div>

                          {selectedEntry && ["item", "setting", "place"].includes(selectedEntry.kind) && (
                            <div className="lh-detail">
                              <article>
                                <small className="lh-eyebrow">
                                  {KINDS[selectedEntry.kind]} · {formatDate(selectedEntry.updated_at)}
                                </small>
                                <h2>{selectedEntry.title}</h2>
                                <p className="lh-body">{selectedEntry.body || "还没有补充描述。"}</p>
                                <div className="lh-actions lh-entry-actions">
                                  <button
                                    type="button"
                                    disabled={busy || selectedEntry.locked || selectedEntry.archived}
                                    onClick={() => beginEdit(entryDraft(selectedEntry))}
                                  >
                                    修订
                                  </button>
                                  <button
                                    type="button"
                                    disabled={busy}
                                    onClick={() => void setFlag(selectedEntry, "locked", !selectedEntry.locked)}
                                  >
                                    {selectedEntry.locked ? "解锁" : "锁定"}
                                  </button>
                                  <button
                                    type="button"
                                    disabled={busy || selectedEntry.locked}
                                    onClick={() => void setFlag(selectedEntry, "archived", !selectedEntry.archived)}
                                  >
                                    {selectedEntry.archived ? "恢复" : "收起"}
                                  </button>
                                </div>

                                <section className="lh-illustration">
                                  <div className="lh-section-heading">
                                    <h3>为这一页配图</h3>
                                    <span className="lh-section-en">ILLUSTRATE</span>
                                  </div>
                                  {imagePrompt === null ? (
                                    <button
                                      type="button"
                                      disabled={busy || pendingDrawing || selectedEntry.archived || !snapshot.image_model}
                                      onClick={() => {
                                        setImageRequest(null);
                                        setImagePrompt(
                                          `为「${selectedEntry.title}」绘制一幅安静的手记插图。\n${selectedEntry.body}\n风格：灰银与琉璃蓝水彩绘本质感，细腻柔和，不要文字。`,
                                        );
                                      }}
                                    >
                                      {snapshot.image_model ? "准备绘制插图" : "需先在魔力回路配置图像模型"}
                                    </button>
                                  ) : (
                                    <div className="lh-illustrate-box">
                                      <textarea
                                        rows={4}
                                        maxLength={12000}
                                        value={imagePrompt}
                                        onChange={e => {
                                          setImageRequest(null);
                                          setImagePrompt(e.target.value);
                                        }}
                                      />
                                      <div className="lh-actions">
                                        <button
                                          type="button"
                                          className="lh-primary"
                                          disabled={busy || pendingDrawing || !imagePrompt.trim()}
                                          onClick={() =>
                                            void run(async () => {
                                              if (!doc) return;
                                              const reqId = imageRequest ?? newClientProtocolId("handbook_image");
                                              setImageRequest(reqId);
                                              await illustrateHandbook(doc.character_id, selectedEntry.id, imagePrompt, reqId);
                                              setImagePrompt(null);
                                              setImageRequest(null);
                                              await refresh();
                                            })
                                          }
                                        >
                                          生成并收进画册
                                        </button>
                                        <button type="button" onClick={() => setImagePrompt(null)}>
                                          取消
                                        </button>
                                      </div>
                                    </div>
                                  )}
                                  {selectedDrawings.map(job => (
                                    <GalleryCard key={job.request_id} job={job} />
                                  ))}
                                </section>
                              </article>
                            </div>
                          )}
                        </div>
                      </div>
                    </section>
                  )}
                </div>
              )}
            </div>
          </div>

          <footer className="lh-footer">
            <span className="lh-footer-motto">✦ 灰之魔女所经之处，皆留星迹</span>
            <span className="lh-footer-status">
              {pendingDrawing
                ? "插画绘制中…"
                : unreadJourneys.length > 0
                  ? `${unreadJourneys.length} 篇见闻待阅`
                  : "LUMOS CHRONICLE"}
            </span>
          </footer>
        </div>

        {!narrow && (
          <>
            {(["n", "e", "s", "w", "se", "sw"] as const).map(mode => (
              <div key={mode} className={`lh-resize lh-resize-${mode}`} aria-hidden="true" {...dragHandlers(mode)} />
            ))}
            <button
              type="button"
              className="lh-grip"
              aria-label="调整手记大小"
              title="拖动或用方向键调整大小 · 双击标题栏复位"
              onKeyDown={nudge}
              {...dragHandlers("se")}
            >
              <svg viewBox="0 0 12 12" aria-hidden="true">
                <path d="M11 5 5 11M11 8.5 8.5 11" />
              </svg>
            </button>
          </>
        )}
      </InteractiveSurface>
      {drag && (
        <InteractiveSurface
          regionId="lumos_handbook_drag"
          className="lh-drag-shield"
          style={{ cursor: CURSORS[drag.mode] }}
          aria-hidden="true"
        />
      )}
    </>,
    document.body,
  );
}

function EntryEditorForm({
  editor,
  docRevision,
  busy,
  allowKindSwitch = false,
  onChange,
  onSyncRevision,
  onCancel,
  onSave,
}: {
  editor: { draft: HandbookDraft; revision: number; character: string };
  docRevision: number;
  busy: boolean;
  allowKindSwitch?: boolean;
  onChange: (draft: HandbookDraft) => void;
  onSyncRevision: () => void;
  onCancel: () => void;
  onSave: () => void;
}) {
  const { draft } = editor;
  return (
    <form
      className="lh-editor-card"
      onSubmit={event => {
        event.preventDefault();
        onSave();
      }}
    >
      <h3>{draft.id ? "修订这一页" : "写下新的一笔"}</h3>
      {allowKindSwitch && (
        <label>
          类型
          <select
            value={draft.kind}
            onChange={e => onChange({ ...draft, kind: e.target.value as EntryKind })}
          >
            <option value="item">随身行囊</option>
            <option value="place">旅途地点</option>
            <option value="setting">世界注记</option>
          </select>
        </label>
      )}
      {draft.kind === "memory" && (
        <label>
          分类
          <select
            value={draft.group}
            onChange={e => onChange({ ...draft, group: e.target.value })}
          >
            {Object.entries(GROUPS).map(([id, label]) => (
              <option key={id} value={id}>
                {label}
              </option>
            ))}
          </select>
        </label>
      )}
      <label>
        标题
        <input
          required
          maxLength={80}
          placeholder="写一句简短的标题…"
          value={draft.title}
          onChange={e => onChange({ ...draft, title: e.target.value })}
        />
      </label>
      <label>
        内容
        <textarea
          rows={4}
          maxLength={6000}
          placeholder="记录值得留下的细节…"
          value={draft.body}
          onChange={e => onChange({ ...draft, body: e.target.value })}
        />
      </label>
      {draft.kind === "item" && (
        <label>
          数量
          <input
            type="number"
            min={0}
            max={9999}
            required
            value={draft.quantity}
            onChange={e => onChange({ ...draft, quantity: Number(e.target.value) })}
          />
        </label>
      )}
      {editor.revision !== docRevision && (
        <p className="lh-muted">
          手记刚刚同步过，
          <button type="button" className="lh-inline-link" onClick={onSyncRevision}>
            以最新版本保存
          </button>
          。
        </p>
      )}
      <div className="lh-actions">
        <button type="submit" className="lh-primary" disabled={busy || editor.revision !== docRevision}>
          {busy ? "留存中…" : "收进手记"}
        </button>
        <button type="button" onClick={onCancel}>
          取消
        </button>
      </div>
    </form>
  );
}

function GalleryCard({ job }: { job: DrawingJob }) {
  const [broken, setBroken] = useState(false);
  return (
    <figure className="lh-drawing">
      {job.status === "finished" && job.drawing && !broken ? (
        <img src={convertFileSrc(job.drawing.image_path)} alt="旅途手记插图" loading="lazy" onError={() => setBroken(true)} />
      ) : (
        <p role="status">
          {job.status === "running"
            ? "插画正在落笔中…"
            : broken
              ? "图片文件暂时无法读取。"
              : job.error ?? "这幅画未能完成。"}
        </p>
      )}
      <figcaption>
        {formatDate(job.created_at)} · {job.model}
      </figcaption>
    </figure>
  );
}
