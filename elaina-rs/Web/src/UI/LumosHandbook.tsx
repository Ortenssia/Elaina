import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { convertFileSrc } from "@tauri-apps/api/core";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import { listenObjectEvents } from "../Service/eventBus";
import { newClientProtocolId, commandBus } from "../Service/commandBus";
import { lifeActivityLabel, lifeMoodLabel, lifeEnergyLabel } from "../Service/lifeState";
import {
  illustrateHandbook,
  journeyScenes,
  markJourneyRead,
  readHandbook,
  readInternalMonologue,
  readLifeNarrative,
  type DiaryArtifact,
  type DrawingJob,
  type HandbookEntry,
  type HandbookSnapshot,
  type InternalMonologueSnapshot,
  type JourneyPage,
  type LifeNarrativeSnapshot,
} from "../Service/lumosHandbook";
import "./LumosHandbook.css";

type Chapter = "now" | "collection" | "memory" | "journey";
type MemoryFilter = "all" | "user" | "shared" | "promise";

const CHAPTERS: { id: Chapter; numeral: string; label: string; subtitle: string }[] = [
  { id: "now", numeral: "I", label: "此刻状态", subtitle: "魔导脉动、心境与内心独白" },
  { id: "collection", numeral: "II", label: "行囊与画册", subtitle: "随身物品、旅途插画与足迹注记" },
  { id: "memory", numeral: "III", label: "铭记的记忆", subtitle: "对话中自动留存的关于你与共同经历" },
  { id: "journey", numeral: "IV", label: "日记与见闻", subtitle: "魔女日记、成长印记与旅途片段" },
];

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

const NEED_LABEL_ZH: Record<string, string> = {
  Curiosity: "好奇探索",
  Expression: "倾诉表达",
  Connection: "与你相伴",
  Rest: "静心歇息",
};

const PHASE_LABEL_ZH: Record<string, string> = {
  Morning: "清晨",
  Afternoon: "午后",
  Evening: "黄昏",
  Night: "静夜",
};

const LEGACY_MONOLOGUE_EXACT: Record<string, string> = {
  "That compliment landed warmly. I feel closer to the user right now.":
    "被这样夸奖，心里暖洋洋的，感觉彼此又更亲近了一点。",
  "That criticism stung a little. I should stay careful and steady.":
    "刚才那句话有点扎心……我还是放慢一点，更细心些比较好。",
  "The user came back after an absence. That return feels reassuring.":
    "分别了一阵子又重新相见，这种回来的感觉真让人安心。",
  "Finishing that task gives me a small sense of competence.":
    "顺利完成这件事，让我心里多了一点踏实的成就感。",
  "A task failed. I should learn from it without getting defensive.":
    "这次没能顺利完成，记下教训，冷静调整后再来吧。",
  "Something interesting appeared; I want to understand it before acting.":
    "刚才留意到了有意思的事情，想先弄明白再行动。",
  "The quiet has stretched out, so I will keep my presence gentle.":
    "已经安静了挺久，我就这样静静陪在旁边，不打扰你。",
  "I was interrupted mid-sentence. Maybe I was talking too long or missed the mark.":
    "话说到一半被打断了，是不是我说太长，或者没跟上你的意思？",
  "Relationship milestone: First long conversation. A dense conversation became the first long shared exchange.":
    "羁绊里程碑：初次长谈 —— 这次畅快的长谈，成了我们最初的深刻回忆。",
  "Relationship milestone: First compliment. The first explicit compliment became a warm relationship marker.":
    "羁绊里程碑：初次夸奖 —— 第一次收到这样直白的夸奖，心里一直暖暖的。",
  "Relationship milestone: First shared task. Completing a task together raised trust and shared history.":
    "羁绊里程碑：初次并肩协作 —— 一起把事情顺利完成，彼此的信任与共同回忆又加深了一分。",
  "Relationship milestone: Seven day streak. Seven days of interaction made the relationship feel more continuous.":
    "羁绊里程碑：同行七日 —— 连续七天的陪伴，让这段旅途显得格外踏实绵长。",
  "Relationship milestone: Thirty day streak. A month-long streak became part of the shared history.":
    "羁绊里程碑：并肩一月 —— 整整一个月的相伴，早已成了旅途中珍贵的印记。",
};

const localizeMonologueThought = (raw: string): string => {
  const trimmed = raw.trim();
  const exact = LEGACY_MONOLOGUE_EXACT[trimmed];
  if (exact) return exact;

  const idleMatch = trimmed.match(/^It has been quiet for about (\d+) minutes\./i);
  if (idleMatch) {
    return `已经安静地过了约 ${idleMatch[1]} 分钟，就这样静静陪在旁边也挺好。`;
  }

  const moodMatch = trimmed.match(/^My mood moved from ([A-Za-z]+) toward ([A-Za-z]+)\./i);
  if (moodMatch) {
    return `心境悄悄从${lifeMoodLabel(moodMatch[1])}转向了${lifeMoodLabel(moodMatch[2])}，开口前先留意一下这份变化吧。`;
  }

  const pullMatch = trimmed.match(/^The strongest pull right now is ([A-Za-z]+)\./i);
  if (pullMatch) {
    const need = NEED_LABEL_ZH[pullMatch[1]] ?? pullMatch[1];
    return `此刻心底最明显的念头是「${need}」，接下来顺着这份心情走吧。`;
  }

  const energyMatch = trimmed.match(/^My energy feels ([A-Za-z]+) now\./i);
  if (energyMatch) {
    return `现在的魔力精力显得有些${lifeEnergyLabel(energyMatch[1])}，还是按自己的节奏慢慢来。`;
  }

  const phaseMatch = trimmed.match(/^The day moved into ([A-Za-z]+)\./i);
  if (phaseMatch) {
    const phase = PHASE_LABEL_ZH[phaseMatch[1]] ?? phaseMatch[1];
    return `天色转入了${phase}，陪伴的节奏也跟着柔和下来吧。`;
  }

  const intenseMatch = trimmed.match(/^([A-Za-z]+) is getting intense\./i);
  if (intenseMatch) {
    const need = NEED_LABEL_ZH[intenseMatch[1]] ?? intenseMatch[1];
    return `「${need}」的念头越来越强烈了，得找个温和又合适的方式安放这份心情。`;
  }

  return trimmed;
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

const mapExternalPage = (page?: string): Chapter => {
  if (page === "memory") return "memory";
  if (page === "journey") return "journey";
  if (page === "item" || page === "setting" || page === "collection") return "collection";
  return "now";
};

const isRawMachineKey = (text: string) => /^[a-z][a-z0-9_.-]*$/i.test(text.trim());

const itemOriginLabel = (entry: HandbookEntry) => {
  if (entry.source_ref?.startsWith("canon:elaina:")) return "原著随身";
  if (entry.source_ref === "auto:dialogue") return "对话自动收入";
  return "旅途珍藏";
};

/* ---------- centered open-book geometry ---------- */
type Geometry = { left: number; top: number; width: number; height: number };
type Drag = { mode: "move" | "n" | "e" | "s" | "w" | "se" | "sw"; x: number; y: number; start: Geometry };
const GEOMETRY_KEY = "elaina.lumosHandbook.geometry.v3";
const MIN_W = 560;
const MIN_H = 440;
const EDGE = 12;

const centeredGeometry = (vw: number, vh: number): Geometry => {
  const width = Math.round(Math.min(900, Math.max(Math.min(MIN_W, vw - 2 * EDGE), vw - 56)));
  const height = Math.round(Math.min(650, Math.max(Math.min(MIN_H, vh - 2 * EDGE), vh - 72)));
  return {
    width,
    height,
    left: Math.round((vw - width) / 2),
    top: Math.round((vh - height) / 2),
  };
};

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
    collection: <><path d="M5 8.5h14l-1.2 11H6.2z" /><path d="M9 8.5V6.8a3 3 0 0 1 6 0v1.7" /></>,
    memory: <path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z" />,
    journey: <><path d="M4 19c3-1 4-4 7-4s4 3 9 1" /><path d="M8.5 9.5 12 3l3.5 6.5" /><path d="M12 3v9" /></>,
    seal: <path d="M12 3.2l2.1 5 5.4.4-4.1 3.5 1.3 5.3L12 14.6l-4.7 2.8 1.3-5.3-4.1-3.5 5.4-.4z" />,
  };
  return <svg className="lh-glyph" viewBox="0 0 24 24" aria-hidden="true" focusable="false">{paths[name]}</svg>;
};

let handbookFontLoaded = false;
function ensureHandbookCalligraphyFontLoaded() {
  if (handbookFontLoaded || typeof FontFace === "undefined") return;
  handbookFontLoaded = true;
  void commandBus
    .getFontPath()
    .then(async (basePath) => {
      if (!basePath) return;
      const fontDir = basePath.replace(/\\/g, "/").replace(/\/[^/]+$/, "");
      const url = convertFileSrc(`${fontDir}/MaShanZheng-Regular.ttf`);
      const face = new FontFace("Ma Shan Zheng", `url("${url}") format("truetype")`, {
        style: "normal",
        weight: "100 900",
        display: "swap",
      });
      const loaded = await face.load();
      document.fonts.add(loaded);
    })
    .catch(() => {
      handbookFontLoaded = false;
    });
}

export default function LumosHandbook({
  open,
  onClose,
  request,
  intimacy,
  closeEyes = false,
  onToggleCloseEyes,
  onOpenSettings,
  onAskAbout,
}: {
  open: boolean;
  onClose: () => void;
  anchor?: { left: number; right: number; top: number };
  request?: { page?: string; journeyId?: string; seq: number };
  intimacy?: number;
  closeEyes?: boolean;
  onToggleCloseEyes?: () => void;
  onOpenSettings?: () => void;
  onAskAbout?: (prompt: string) => void;
}) {
  const [snapshot, setSnapshot] = useState<HandbookSnapshot | null>(null);
  const [monologues, setMonologues] = useState<InternalMonologueSnapshot | null>(null);
  const [narrative, setNarrative] = useState<LifeNarrativeSnapshot | null>(null);
  const [chapter, setChapter] = useState<Chapter>("now");
  const [selectedStoryKey, setSelectedStoryKey] = useState<string | null>(null);
  const [memoryFilter, setMemoryFilter] = useState<MemoryFilter>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [drawingEntryId, setDrawingEntryId] = useState<string | null>(null);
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

  useEffect(() => {
    if (open) ensureHandbookCalligraphyFontLoaded();
  }, [open]);

  const refresh = useCallback(async () => {
    const sequence = ++requestSequence.current;
    setLoading(true);
    try {
      const [bookRes, monoRes, narRes] = await Promise.allSettled([
        readHandbook(),
        readInternalMonologue(16),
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
    if (request.journeyId) setSelectedStoryKey(`journey:${request.journeyId}`);
  }, [request]);

  const doc = snapshot?.document;
  const entries = (doc?.entries ?? []).filter(entry => !entry.archived);
  const journeys = (doc?.journeys ?? []).slice().reverse();
  const unreadJourneys = journeys.filter(item => !item.read_at);
  const allDrawings = (doc?.drawings ?? []).slice().reverse();
  const finishedDrawings = allDrawings.filter(job => job.status === "finished" && job.drawing);
  const pendingDrawing = allDrawings.some(job => job.status === "running");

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

  const triggerIllustration = (entry: HandbookEntry) =>
    run(async () => {
      if (!doc || !snapshot?.image_model || pendingDrawing) return;
      setDrawingEntryId(entry.id);
      const reqId = newClientProtocolId("handbook_image");
      const prompt = `为灰之魔女伊蕾娜的随身藏品「${entry.title}」绘制一幅精致的水彩绘本插图。描述：${entry.body}。色调：灰银与琉璃蓝，柔和光影，无任何文字。`;
      await illustrateHandbook(doc.character_id, entry.id, prompt, reqId);
      setDrawingEntryId(null);
      await refresh();
    });

  const askElaina = (promptText: string) => {
    if (!onAskAbout) return;
    onClose();
    onAskAbout(promptText);
  };

  /* centered book geometry */
  const vw = viewport.width;
  const vh = viewport.height;
  const compact = vw < 620;
  const placed: Geometry = compact
    ? { left: 12, top: 12, width: vw - 24, height: vh - 24 }
    : geometry
      ? clampGeometry(geometry, vw, vh)
      : centeredGeometry(vw, vh);

  const beginDrag = (mode: Drag["mode"]) => (event: ReactPointerEvent<HTMLElement>) => {
    if (event.button !== 0 || compact) return;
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

  const resetGeometry = () => {
    setGeometry(null);
    saveGeometry(null);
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
  const recentMonologues = (() => {
    const seen = new Set<string>();
    const result: Array<(NonNullable<InternalMonologueSnapshot["entries"]>[number]) & { localizedThought: string }> = [];
    for (const entry of (monologues?.entries ?? []).slice().reverse()) {
      const localizedThought = localizeMonologueThought(entry.thought);
      const dedupeKey = localizedThought.trim();
      if (!dedupeKey || seen.has(dedupeKey)) continue;
      seen.add(dedupeKey);
      result.push({ ...entry, localizedThought });
      if (result.length >= 10) break;
    }
    return result;
  })();
  const diaries: DiaryArtifact[] = narrative?.diaries ?? [];
  const growthMarkers = (narrative?.growth_markers ?? []).slice().reverse();

  // Auto-maintained satchel items, places, and settings
  const satchelItems = entries.filter(e => e.kind === "item");
  const placesAndNotes = entries.filter(e => e.kind === "place" || e.kind === "setting");

  // Unified auto-maintained memory feed (curated/promises + live Memora facts & experiences)
  const memoryEntries = entries.filter(e => e.kind === "memory");
  const liveSources = (snapshot?.sources ?? []).filter(s => !s.curated);
  const q = searchQuery.trim().toLowerCase();

  const memoryFeed = [
    ...memoryEntries.map(entry => ({
      id: `entry:${entry.id}`,
      group: entry.group || "shared",
      title: entry.title,
      body: entry.body,
      at: entry.updated_at,
    })),
    ...liveSources.map(source => ({
      id: `source:${source.id}`,
      group: source.group || "shared",
      title: source.title || source.label,
      body: source.body,
      at: source.at,
    })),
  ].filter(item => {
    if (memoryFilter !== "all" && item.group !== memoryFilter) return false;
    if (q && !`${item.title} ${item.body}`.toLowerCase().includes(q)) return false;
    return true;
  });

  // Unified story timeline (Diaries + Offline Journeys)
  type StoryItem =
    | { kind: "diary"; key: string; title: string; subtitle: string; body: string; at: string; diary: DiaryArtifact }
    | { kind: "journey"; key: string; title: string; subtitle: string; body: string; at: string; unread: boolean; journey: JourneyPage };

  const storyFeed: StoryItem[] = [
    ...diaries.map((diary, idx) => {
      const diaryAt = diary.created_at ?? diary.modified ?? diary.date ?? "";
      return {
        kind: "diary" as const,
        key: `diary:${diary.id ?? diary.path ?? idx}`,
        title: diary.title || `魔女日记 · ${formatDate(diaryAt) || `#${idx + 1}`}`,
        subtitle: "伊蕾娜亲笔日记",
        body: diary.body || diary.content || diary.summary || "",
        at: diaryAt,
        diary,
      };
    }),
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

  const chapterCounts: Record<Chapter, number> = {
    now: recentMonologues.length,
    collection: satchelItems.length + finishedDrawings.length,
    memory: memoryEntries.length + liveSources.length,
    journey: storyFeed.length,
  };

  return createPortal(
    <>
      <InteractiveSurface
        regionId="lumos_handbook"
        elementRef={region}
        className={`lumos-handbook ${drag ? "is-dragging" : ""}`}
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
        <div className="lh-book">
          {/* ===== LEFT GRIMOIRE SPINE ===== */}
          <aside className="lh-spine">
            <div
              className="lh-spine-head"
              {...dragHandlers("move")}
              onDoubleClick={resetGeometry}
              title={compact ? undefined : "拖动移动 · 双击居中复位"}
            >
              <span className="lh-eyebrow">ASHEN WITCH</span>
              <h1>
                灰之魔女手记<span>✦</span>
              </h1>
            </div>

            {typeof intimacy === "number" && (
              <div className="lh-bond-card">
                <div className="lh-bond-top">
                  <span>旅程羁绊</span>
                  <em>{bondTierLabel(intimacy)}</em>
                </div>
                <div className="lh-bond-score">{intimacy.toFixed(1)}</div>
                <span className="lh-meter">
                  <span style={{ width: `${Math.max(0, Math.min(100, intimacy))}%` }} />
                </span>
              </div>
            )}

            <nav className="lh-nav" aria-label="手记章节">
              {CHAPTERS.map(item => (
                <button
                  key={item.id}
                  type="button"
                  aria-current={chapter === item.id ? "page" : undefined}
                  onClick={() => {
                    setChapter(item.id);
                    setSearchQuery("");
                  }}
                >
                  <span className="lh-nav-numeral">{item.numeral}</span>
                  <Glyph name={item.id} />
                  <span className="lh-nav-label">{item.label}</span>
                  {item.id === "journey" && unreadJourneys.length > 0 ? (
                    <span className="lh-nav-badge is-unread">{unreadJourneys.length}</span>
                  ) : chapterCounts[item.id] > 0 ? (
                    <span className="lh-nav-count">{chapterCounts[item.id]}</span>
                  ) : null}
                </button>
              ))}
            </nav>

            <div className="lh-spine-foot">
              <div className="lh-auto-pill">
                <span className="lh-auto-dot" aria-hidden="true" />
                <span>对话后自动记录</span>
              </div>
              {onToggleCloseEyes && (
                <button
                  type="button"
                  className={`lh-trunk-seal ${closeEyes ? "is-active" : ""}`}
                  onClick={onToggleCloseEyes}
                  title="切换闭眼回避（暂停桌面视觉与主动微思）"
                >
                  <span>{closeEyes ? "✕ 闭眼回避中" : "● 桌面感知开启"}</span>
                  <span>{closeEyes ? "恢复" : "回避"}</span>
                </button>
              )}
              {onOpenSettings && (
                <button
                  type="button"
                  className="lh-trunk-settings"
                  onClick={() => {
                    onClose();
                    onOpenSettings();
                  }}
                >
                  ✦ 打开星相仪设定
                </button>
              )}
              <button
                type="button"
                className="lh-sync-btn"
                disabled={busy || loading}
                onClick={() => {
                  setError("");
                  void refresh();
                }}
                title="立即同步最新记录"
              >
                {loading ? "同步中…" : "↻ 同步"}
              </button>
            </div>
          </aside>

          {/* ===== RIGHT OPEN READING PAGE ===== */}
          <div className="lh-page">
            <header
              className="lh-page-head"
              {...dragHandlers("move")}
              onDoubleClick={event => {
                if (!(event.target as HTMLElement).closest("button")) resetGeometry();
              }}
              title={compact ? undefined : "拖动移动 · 双击居中复位"}
            >
              <div>
                <h2>{CHAPTERS.find(item => item.id === chapter)?.label}</h2>
                <p>{CHAPTERS.find(item => item.id === chapter)?.subtitle}</p>
              </div>
              <div className="lh-head-actions">
                {chapter === "journey" && unreadJourneys.length > 0 && (
                  <button type="button" className="lh-pill-btn" disabled={busy} onClick={() => void markAllJourneysRead()}>
                    全部标为已读 ({unreadJourneys.length})
                  </button>
                )}
                <button type="button" className="lh-close-btn" onClick={onClose} aria-label="合上手记">
                  ×
                </button>
              </div>
            </header>

            {error && (
              <div className="lh-error" role="alert">
                {error}
              </div>
            )}

            <div className="lh-scroll">
              {!snapshot ? (
                <div className="lh-empty">{loading ? "正在翻开灰之魔女的手记…" : "未能读取手记，请点击左下角同步。"}</div>
              ) : (
                <>
                  {/* ========== I. NOW & INNER MONOLOGUE ========== */}
                  {chapter === "now" && (
                    <section className="lh-section-stack">
                      <div className="lh-hero" data-phase={phaseKey}>
                        <div className="lh-hero-top">
                          <span className="lh-time-latin">{phaseMeta.latin}</span>
                          <span className="lh-time-zh">· {phaseMeta.zh}</span>
                        </div>
                        <p className="lh-epigraph">
                          {(life?.needs.dominant && NEEDS[life.needs.dominant]) ??
                            (life?.needs.hint ? `「${life.needs.hint}」` : "「星光落于纸页，记下与你同行的每一程。」")}
                        </p>
                        <div className="lh-hero-metrics">
                          <div>
                            <small>此刻心境</small>
                            <strong>{life ? lifeMoodLabel(currentState?.mood ?? life.emotion.mood) : "平静"}</strong>
                          </div>
                          <div>
                            <small>正在做的事</small>
                            <strong>{lifeActivityLabel(currentState?.activity)}</strong>
                          </div>
                          <div>
                            <small>魔力精力</small>
                            <div className="lh-energy-row">
                              <strong>{life ? lifeEnergyLabel(currentState?.energy_label ?? life.energy.label) : "充沛"}</strong>
                              <span>{Math.round(energyLevel * 100)}%</span>
                            </div>
                            <span className="lh-meter">
                              <span style={{ width: `${energyLevel * 100}%` }} />
                            </span>
                          </div>
                        </div>
                      </div>

                      {narrative?.reflection_summary && (
                        <blockquote className="lh-reflection">
                          <span className="lh-reflection-tag">✦ 近期旅途自省</span>
                          <p>{narrative.reflection_summary}</p>
                        </blockquote>
                      )}

                      <div className="lh-block">
                        <div className="lh-block-head">
                          <h3>伊蕾娜的内心独白</h3>
                          <span className="lh-en-tag">INNER MONOLOGUE</span>
                        </div>
                        {recentMonologues.length > 0 ? (
                          <div className="lh-grid-2">
                            {recentMonologues.map(item => (
                              <article key={item.id} className="lh-card lh-monologue-card">
                                <header>
                                  <span className="lh-badge">{MONOLOGUE_KIND_LABEL[item.kind] ?? item.kind}</span>
                                  <time>{formatDate(item.created_at)}</time>
                                </header>
                                <p>「{item.localizedThought}」</p>
                                {onAskAbout && (
                                  <footer>
                                    <button
                                      type="button"
                                      className="lh-link-btn"
                                      onClick={() => askElaina(`你刚才心里在想：「${item.localizedThought.slice(0, 60)}」，怎么突然想到这个啦？`)}
                                    >
                                      聊聊这个念头 →
                                    </button>
                                  </footer>
                                )}
                              </article>
                            ))}
                          </div>
                        ) : (
                          <div className="lh-empty-soft">
                            她此刻正安静陪伴着你，相处中泛起的碎碎念与心事会自动浮现在这里。
                          </div>
                        )}
                      </div>
                    </section>
                  )}

                  {/* ========== II. AUTO-MAINTAINED SATCHEL, GALLERY & PLACES ========== */}
                  {chapter === "collection" && (
                    <section className="lh-section-stack">
                      <div className="lh-block">
                        <div className="lh-block-head">
                          <h3>随身行囊</h3>
                          <span className="lh-en-tag">WITCH&apos;S SATCHEL · {satchelItems.length}</span>
                        </div>
                        <p className="lh-subnote">
                          对话中送给伊蕾娜的礼物、点心、书签或旅途纪念品会自动收入行囊，用完或吃掉后也会自动更新数量。
                        </p>
                        {satchelItems.length > 0 ? (
                          <div className="lh-grid-2">
                            {satchelItems.map(item => (
                              <article key={item.id} className="lh-card lh-item-card">
                                <header>
                                  <span className="lh-badge">{itemOriginLabel(item)}</span>
                                  <span className="lh-qty">×{item.quantity || 1}</span>
                                </header>
                                <h4>{item.title}</h4>
                                <p>{item.body || "安静收在魔女的旅行包里。"}</p>
                                <footer>
                                  {snapshot.image_model && (
                                    <button
                                      type="button"
                                      className="lh-ghost-btn"
                                      disabled={busy || pendingDrawing}
                                      onClick={() => void triggerIllustration(item)}
                                    >
                                      {drawingEntryId === item.id ? "绘制中…" : "✦ 绘制插图"}
                                    </button>
                                  )}
                                  {onAskAbout && (
                                    <button
                                      type="button"
                                      className="lh-link-btn"
                                      onClick={() => askElaina(`你包里那件「${item.title}」现在还带着吗？给我讲讲它吧。`)}
                                    >
                                      聊聊这件物品 →
                                    </button>
                                  )}
                                </footer>
                              </article>
                            ))}
                          </div>
                        ) : (
                          <div className="lh-empty-soft">行囊暂时空空如也，试着在聊天里送伊蕾娜一份小礼物吧。</div>
                        )}
                      </div>

                      {finishedDrawings.length > 0 && (
                        <div className="lh-block">
                          <div className="lh-block-head">
                            <h3>旅途画册</h3>
                            <span className="lh-en-tag">GALLERY · {finishedDrawings.length}</span>
                          </div>
                          <div className="lh-gallery-grid">
                            {finishedDrawings.map(job => (
                              <GalleryCard key={job.request_id} job={job} />
                            ))}
                          </div>
                        </div>
                      )}

                      {placesAndNotes.length > 0 && (
                        <div className="lh-block">
                          <div className="lh-block-head">
                            <h3>足迹与世界注记</h3>
                            <span className="lh-en-tag">PLACES &amp; NOTES · {placesAndNotes.length}</span>
                          </div>
                          <div className="lh-grid-2">
                            {placesAndNotes.map(note => (
                              <article key={note.id} className="lh-card">
                                <header>
                                  <span className="lh-badge">{note.kind === "place" ? "旅途地点" : "世界注记"}</span>
                                  <time>{formatDate(note.updated_at)}</time>
                                </header>
                                <h4>{note.title}</h4>
                                {note.body && <p>{note.body}</p>}
                              </article>
                            ))}
                          </div>
                        </div>
                      )}
                    </section>
                  )}

                  {/* ========== III. AUTO-MAINTAINED MEMORIES ========== */}
                  {chapter === "memory" && (
                    <section className="lh-section-stack">
                      <div className="lh-filter-bar">
                        <input
                          aria-label="搜索记忆"
                          placeholder="搜索伊蕾娜记住的细节、喜好或约定…"
                          value={searchQuery}
                          onChange={e => setSearchQuery(e.target.value)}
                        />
                        <div className="lh-pill-row" role="tablist" aria-label="记忆分类">
                          {(
                            [
                              ["all", "全部"],
                              ["user", "关于你"],
                              ["shared", "共同经历"],
                              ["promise", "重要约定"],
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
                      </div>

                      {snapshot.source_error && (
                        <div className="lh-error" role="alert">
                          记忆库读取受限：{snapshot.source_error}
                        </div>
                      )}

                      {memoryFeed.length > 0 ? (
                        <div className="lh-grid-2">
                          {memoryFeed.map(item => {
                            const showHeading = Boolean(item.title && !isRawMachineKey(item.title) && item.title !== item.body);
                            const primaryText = item.body || item.title;
                            return (
                              <article key={item.id} className="lh-card">
                                <header>
                                  <span className="lh-badge">{GROUPS[item.group] ?? "记忆"}</span>
                                  <time>{formatDate(item.at)}</time>
                                </header>
                                {showHeading && <h4>{item.title}</h4>}
                                <p className={showHeading ? "" : "lh-card-lead"}>{primaryText}</p>
                                {onAskAbout && (
                                  <footer>
                                    <button
                                      type="button"
                                      className="lh-link-btn"
                                      onClick={() =>
                                        askElaina(`你还记得这件事吗：「${primaryText.slice(0, 72)}」？`)
                                      }
                                    >
                                      聊聊这件事 →
                                    </button>
                                  </footer>
                                )}
                              </article>
                            );
                          })}
                        </div>
                      ) : (
                        <div className="lh-empty-soft">
                          {searchQuery
                            ? "手记里还没有找到匹配的片段。"
                            : "多和伊蕾娜聊聊天，她记住的关于你的细节、约定与共同经历会自动沉淀在这里。"}
                        </div>
                      )}
                    </section>
                  )}

                  {/* ========== IV. DIARIES, GROWTH & JOURNEYS ========== */}
                  {chapter === "journey" && (
                    <section className="lh-section-stack">
                      {growthMarkers.length > 0 && (
                        <div className="lh-growth-strip">
                          <span className="lh-en-tag">GROWTH MARKERS · 成长印记</span>
                          <div className="lh-growth-tags">
                            {growthMarkers.slice(0, 10).map(marker => (
                              <span key={marker.id} className="lh-growth-pill" title={formatDate(marker.created_at)}>
                                ✦ {marker.text}
                              </span>
                            ))}
                          </div>
                        </div>
                      )}

                      {storyFeed.length === 0 ? (
                        <div className="lh-empty-soft">
                          随着陪伴一天天延续，伊蕾娜写下的日记与旅途见闻会自动装订在这里。
                        </div>
                      ) : (
                        <div className="lh-story-split">
                          <ol className="lh-story-list" aria-label="日记与见闻目录">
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

                          <div className="lh-story-reader">
                            {activeStory?.kind === "journey" ? (
                              <article>
                                <span className="lh-eyebrow">
                                  {activeStory.journey.scene_label} ·{" "}
                                  {formatAway(activeStory.journey.last_observed_at, activeStory.journey.resumed_at)}
                                </span>
                                <h3>
                                  {formatDate(activeStory.journey.last_observed_at)} —{" "}
                                  {formatDate(activeStory.journey.resumed_at)}
                                </h3>
                                {activeStory.journey.endpoint && (
                                  <p className="lh-reader-meta">
                                    归来时 · {lifeMoodLabel(activeStory.journey.endpoint.mood)} ·{" "}
                                    {lifeEnergyLabel(activeStory.journey.endpoint.energy_label)} ·{" "}
                                    {lifeActivityLabel(activeStory.journey.endpoint.activity)}
                                  </p>
                                )}
                                <p className="lh-prose">{activeStory.journey.premise}</p>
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
                              <article>
                                <span className="lh-eyebrow">ELAINA DIARY · {formatDate(activeStory.at)}</span>
                                <h3>{activeStory.title}</h3>
                                <p className="lh-prose">{activeStory.body || "（这一页只留下一缕淡淡的墨香。）"}</p>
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
                </>
              )}
            </div>
          </div>
        </div>

        {!compact && (
          <>
            {(["n", "e", "s", "w", "se", "sw"] as const).map(mode => (
              <div key={mode} className={`lh-resize lh-resize-${mode}`} aria-hidden="true" {...dragHandlers(mode)} />
            ))}
            <button
              type="button"
              className="lh-grip"
              aria-label="调整手记大小"
              title="拖动调整大小 · 双击顶部居中复位"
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

function GalleryCard({ job }: { job: DrawingJob }) {
  const [broken, setBroken] = useState(false);
  return (
    <figure className="lh-drawing">
      {job.status === "finished" && job.drawing && !broken ? (
        <img src={convertFileSrc(job.drawing.image_path)} alt="旅途手记插图" loading="lazy" onError={() => setBroken(true)} />
      ) : (
        <p role="status">
          {job.status === "running" ? "插画正在落笔中…" : "图片文件暂时无法读取。"}
        </p>
      )}
      <figcaption>{formatDate(job.created_at)}</figcaption>
    </figure>
  );
}
