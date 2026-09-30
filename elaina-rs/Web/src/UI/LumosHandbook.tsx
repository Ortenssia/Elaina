import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { convertFileSrc } from "@tauri-apps/api/core";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import { listenObjectEvents } from "../Service/eventBus";
import { newClientProtocolId } from "../Service/commandBus";
import { lifeActivityLabel, lifeMoodLabel, lifeEnergyLabel } from "../Service/lifeState";
import { editHandbook, entryDraft, flagHandbook, illustrateHandbook, journeyScenes, markJourneyRead, readHandbook,
  type HandbookDraft, type HandbookEntry, type HandbookSnapshot, type EntryKind, type DrawingJob, type JourneyPage } from "../Service/lumosHandbook";
import "./LumosHandbook.css";

type Page = "now" | "journey" | "item" | "memory" | "setting" | "history";
const pages: { id: Page; label: string; subtitle: string }[] = [
  { id: "now", label: "此刻", subtitle: "旅途正在继续" }, { id: "journey", label: "旅途", subtitle: "不在一起的时光" },
  { id: "item", label: "行囊", subtitle: "随身携带的故事" }, { id: "memory", label: "记忆", subtitle: "值得留下的片段" },
  { id: "setting", label: "世界", subtitle: "地点与固定设定" }, { id: "history", label: "足迹", subtitle: "每一次改变都有来处" },
];
const kinds: Record<EntryKind, string> = { item: "物品", memory: "记忆", setting: "设定", place: "地点" };
const groups: Record<string, string> = { shared: "共同经历", user: "关于你", promise: "约定" };
const phases: Record<string, string> = { Morning: "清晨", Afternoon: "午后", Evening: "傍晚", Night: "夜晚" };
const needs: Record<string, string> = { Curiosity: "想去看看没见过的风景。", Expression: "有些话，想说给你听。", Connection: "想和你多聊一会儿。", Rest: "想找个安静的地方歇一歇。" };
const date = (value: string) => { const time = new Date(value); return Number.isNaN(time.valueOf()) ? value : time.toLocaleString("zh-CN", { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" }); };
const away = (from: string, to: string) => {
  const hours = (Date.parse(to) - Date.parse(from)) / 3_600_000;
  if (!Number.isFinite(hours) || hours <= 0) return "";
  return hours >= 48 ? `分别约 ${Math.round(hours / 24)} 天` : `分别约 ${Math.max(1, Math.round(hours))} 小时`;
};
const empty = (kind: EntryKind): HandbookDraft => ({ id: "", kind, title: "", body: "", group: "shared", quantity: 1, links: [], source_ref: null });

/* ---------- panel geometry: move, resize, remember ---------- */
type Geometry = { left: number; top: number; width: number; height: number };
type Drag = { mode: "move" | "n" | "e" | "s" | "w" | "se" | "sw"; x: number; y: number; start: Geometry };
const GEOMETRY_KEY = "elaina.lumosHandbook.geometry.v1";
const MIN_W = 340, MIN_H = 420, EDGE = 8;
const clampGeometry = (g: Geometry, vw: number, vh: number): Geometry => {
  const width = Math.round(Math.min(Math.max(g.width, Math.min(MIN_W, vw - 2 * EDGE)), vw - 2 * EDGE));
  const height = Math.round(Math.min(Math.max(g.height, Math.min(MIN_H, vh - 2 * EDGE)), vh - 2 * EDGE));
  return {
    width, height,
    left: Math.round(Math.min(Math.max(g.left, EDGE), vw - width - EDGE)),
    top: Math.round(Math.min(Math.max(g.top, EDGE), vh - height - EDGE)),
  };
};
// Per-viewer convenience only; the handbook document holds durable state.
const loadGeometry = (): Geometry | null => {
  try {
    const value = JSON.parse(window.localStorage.getItem(GEOMETRY_KEY) ?? "null");
    return value && ["left", "top", "width", "height"].every(key => Number.isFinite(value[key])) ? value : null;
  } catch { return null; }
};
const saveGeometry = (value: Geometry | null) => {
  try { if (value) window.localStorage.setItem(GEOMETRY_KEY, JSON.stringify(value)); else window.localStorage.removeItem(GEOMETRY_KEY); } catch { /* storage unavailable */ }
};
const cursors: Record<Drag["mode"], string> = { move: "grabbing", n: "ns-resize", s: "ns-resize", e: "ew-resize", w: "ew-resize", se: "nwse-resize", sw: "nesw-resize" };

/* ---------- small inline glyphs (no emoji, no icon font) ---------- */
const Glyph = ({ name }: { name: Page | "seal" }) => {
  const paths: Record<string, ReactNode> = {
    now: <><circle cx="12" cy="12" r="4.2"/><path d="M12 2.5v2.2M12 19.3v2.2M2.5 12h2.2M19.3 12h2.2M5.3 5.3l1.6 1.6M17.1 17.1l1.6 1.6M5.3 18.7l1.6-1.6M17.1 6.9l1.6-1.6"/></>,
    journey: <><path d="M4 19c3-1 4-4 7-4s4 3 9 1"/><path d="M8.5 9.5 12 3l3.5 6.5"/><path d="M12 3v9"/></>,
    item: <><path d="M5 8.5h14l-1.2 11H6.2z"/><path d="M9 8.5V6.8a3 3 0 0 1 6 0v1.7"/></>,
    memory: <><path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z"/></>,
    setting: <><circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.6 2.4 2.6 14.6 0 17M12 3.5c-2.6 2.4-2.6 14.6 0 17"/></>,
    history: <><path d="M8 20c-1.6 0-2.6-1.5-2.2-3.5.4-2 1.6-3 2.8-2.6 1.2.4 1.2 2 .8 3.4-.4 1.5-.6 2.7-1.4 2.7z"/><path d="M15.6 12.5c-1.2 0-2-1.3-1.7-3 .3-1.8 1.3-2.7 2.3-2.4 1 .4 1 1.8.7 3-.3 1.4-.6 2.4-1.3 2.4z"/></>,
    seal: <path d="M12 3.2l2.1 5 5.4.4-4.1 3.5 1.3 5.3L12 14.6l-4.7 2.8 1.3-5.3-4.1-3.5 5.4-.4z"/>,
  };
  return <svg className="lh-glyph" viewBox="0 0 24 24" aria-hidden="true" focusable="false">{paths[name]}</svg>;
};

export default function LumosHandbook({ open, onClose, anchor, request }: {
  open: boolean; onClose: () => void; anchor?: { left: number; right: number; top: number };
  /** External navigation, e.g. from the journey reminder. `seq` changes per request. */
  request?: { page?: string; journeyId?: string; seq: number };
}) {
  const [snapshot, setSnapshot] = useState<HandbookSnapshot | null>(null);
  const [page, setPage] = useState<Page>("now");
  const [expanded, setExpanded] = useState(false);
  const [selected, setSelected] = useState<string | null>(null);
  const [journeyId, setJourneyId] = useState<string | null>(null);
  const [editor, setEditor] = useState<{ draft: HandbookDraft; revision: number; character: string } | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(false);
  const [archived, setArchived] = useState(false);
  const [filter, setFilter] = useState("");
  const [group, setGroup] = useState("");
  const [showCurated, setShowCurated] = useState(false);
  const [sourcesOpen, setSourcesOpen] = useState(true);
  const [imagePrompt, setImagePrompt] = useState<string | null>(null);
  const [imageRequest, setImageRequest] = useState<string | null>(null);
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
      const next = await readHandbook();
      if (sequence === requestSequence.current) { setSnapshot(next); }
    } catch (reason) { if (sequence === requestSequence.current) setError(String(reason)); }
    finally { if (sequence === requestSequence.current) setLoading(false); }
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
    }).then(cleanup => { if (disposed) cleanup(); else unlisten = cleanup; }).catch(reason => setError(String(reason)));
    const interval = window.setInterval(() => { if (!document.hidden) void refresh(); }, 15000);
    return () => { disposed = true; requestSequence.current++; unlisten?.(); window.clearInterval(interval); };
  }, [open, refresh]);

  useEffect(() => {
    if (!open) return;
    const previous = document.activeElement as HTMLElement | null;
    region.current?.focus();
    const dismiss = (event: KeyboardEvent) => {
      if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); closeRef.current(); }
    };
    const resize = () => setViewport({ width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("keydown", dismiss, true);
    window.addEventListener("resize", resize);
    return () => { window.removeEventListener("keydown", dismiss, true); window.removeEventListener("resize", resize); previous?.focus({ preventScroll: true }); setDrag(null); };
  }, [open]);

  useEffect(() => {
    if (!request) return;
    if (request.page && pages.some(item => item.id === request.page)) { setPage(request.page as Page); setSelected(null); setEditor(null); }
    if (request.journeyId) setJourneyId(request.journeyId);
  }, [request]);

  const doc = snapshot?.document;
  const entries = doc?.entries ?? [];
  const journeys = (doc?.journeys ?? []).slice().reverse();
  const unreadJourneys = journeys.filter(item => !item.read_at).length;
  const active = entries.filter(entry => !entry.archived);
  const current = entries.find(entry => entry.id === selected);
  const drawingJobs = (doc?.drawings ?? []).filter(job => job.entry_id === selected).slice().reverse();
  const pending = doc?.drawings.some(job => job.status === "running") ?? false;
  const scopedEditor = editor && editor.character === doc?.character_id ? editor : null;
  const go = (entry: HandbookEntry) => {
    setSelected(entry.id); setPage(entry.kind === "place" ? "setting" : entry.kind);
    setEditor(null); setImagePrompt(null); setImageRequest(null);
    setArchived(entry.archived); setFilter(""); setGroup("");
  };
  const navigate = (next: Page) => { setPage(next); setSelected(null); setImagePrompt(null); setImageRequest(null); setFilter(""); setGroup(""); };
  const run = async (action: () => Promise<void>) => {
    if (mutation.current) return;
    mutation.current = true; setBusy(true); setError("");
    try { await action(); } catch (reason) { setError(String(reason)); }
    finally { mutation.current = false; setBusy(false); }
  };
  const beginEdit = (draft: HandbookDraft) => {
    if (!doc) return;
    setEditor({ draft, revision: doc.revision, character: doc.character_id }); setImagePrompt(null);
  };
  const setFlag = (entry: HandbookEntry, flag: "locked" | "archived", value: boolean) => run(async () => {
    if (!doc) return;
    setSnapshot(await flagHandbook(doc.character_id, doc.revision, entry.id, flag, value));
    setArchived(flag === "archived" ? value : entry.archived);
  });
  const openJourney = (item: JourneyPage) => {
    setJourneyId(item.id);
    if (!item.read_at && doc) void markJourneyRead(doc.character_id, item.id).catch(() => {});
  };

  /* geometry */
  const vw = viewport.width, vh = viewport.height;
  const narrow = vw < 480;
  const sideWidth = Math.min(428, vw - 32);
  const sideHeight = Math.min(790, vh - 64);
  const placed: Geometry = narrow ? { left: 12, top: 12, width: vw - 24, height: vh - 24 }
    : geometry ? clampGeometry(geometry, vw, vh)
    : expanded ? (() => { const width = Math.min(1040, vw - 40), height = Math.min(860, vh - 64); return { left: Math.round((vw - width) / 2), top: 32, width, height }; })()
    : anchor ? {
      left: anchor.left - sideWidth - 20 >= 16 ? anchor.left - sideWidth - 20
        : anchor.right + sideWidth + 36 <= vw ? anchor.right + 20 : 16,
      top: Math.max(16, Math.min(anchor.top, vh - sideHeight - 16)), width: sideWidth, height: sideHeight,
    } : { left: 24, top: 32, width: sideWidth, height: sideHeight };

  const beginDrag = (mode: Drag["mode"]) => (event: ReactPointerEvent<HTMLElement>) => {
    if (event.button !== 0 || narrow) return;
    if (mode === "move" && (event.target as HTMLElement).closest("button, input, select, textarea, a")) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    setDrag({ mode, x: event.clientX, y: event.clientY, start: placed });
  };
  const moveDrag = (event: ReactPointerEvent<HTMLElement>) => {
    if (!drag) return;
    const dx = event.clientX - drag.x, dy = event.clientY - drag.y;
    const s = drag.start;
    let next: Geometry = { ...s };
    const mode = drag.mode;
    if (mode === "move") next = { ...s, left: s.left + dx, top: s.top + dy };
    if (mode === "e" || mode === "se") next.width = s.width + dx;
    if (mode === "s" || mode === "se" || mode === "sw") next.height = s.height + dy;
    if (mode === "n") { next.top = s.top + dy; next.height = s.height - dy; }
    if (mode === "w" || mode === "sw") {
      const width = Math.max(Math.min(MIN_W, vw - 2 * EDGE), s.width - dx);
      next.left = s.left + s.width - width; next.width = width;
    }
    setGeometry(clampGeometry(next, vw, vh));
    setExpanded(false);
  };
  const endDrag = (event: ReactPointerEvent<HTMLElement>) => {
    if (!drag) return;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
    setDrag(null);
    setGeometry(value => { saveGeometry(value); return value; });
  };
  const nudge = (event: React.KeyboardEvent<HTMLButtonElement>) => {
    const step = event.shiftKey ? 64 : 16;
    const delta = { ArrowRight: [step, 0], ArrowLeft: [-step, 0], ArrowDown: [0, step], ArrowUp: [0, -step] }[event.key];
    if (!delta) return;
    event.preventDefault(); event.stopPropagation();
    const next = clampGeometry({ ...placed, width: placed.width + delta[0], height: placed.height + delta[1] }, vw, vh);
    setGeometry(next); saveGeometry(next); setExpanded(false);
  };
  const resetGeometry = () => { setGeometry(null); saveGeometry(null); setExpanded(false); };
  const dragHandlers = (mode: Drag["mode"]) => ({ onPointerDown: beginDrag(mode), onPointerMove: moveDrag, onPointerUp: endDrag, onPointerCancel: endDrag });

  if (!open) return null;
  const visible = entries.filter(entry => entry.archived === archived && (page === "setting" ? ["setting", "place"].includes(entry.kind) : entry.kind === page)
    && (!group || entry.group === group) && `${entry.title} ${entry.body}`.toLowerCase().includes(filter.toLowerCase()));
  const sources = (snapshot?.sources ?? []).filter(source => showCurated || !source.curated);
  const curatedCount = (snapshot?.sources ?? []).filter(source => source.curated).length;
  const life = snapshot?.life;
  const currentState = life?.companion_state;
  const phaseKey = life?.time.phase ?? (() => { const hour = life?.time.local_hour ?? new Date().getHours(); return hour >= 6 && hour < 10 ? "Morning" : hour >= 10 && hour < 16 ? "Afternoon" : hour >= 16 && hour < 21 ? "Evening" : "Night"; })();
  const energyLevel = Math.max(0, Math.min(1, currentState?.energy_level ?? life?.energy.level ?? 0));
  const selectedJourney = journeys.find(item => item.id === journeyId) ?? null;
  const latestJourney = journeys[0];

  return createPortal(<>
    <InteractiveSurface regionId="lumos_handbook" elementRef={region}
      className={`lumos-handbook ${expanded ? "is-expanded" : ""} ${drag ? "is-dragging" : ""}`}
      style={{ left: placed.left, top: placed.top, width: placed.width, height: placed.height }}
      role="dialog" aria-label="Lumos 旅途手记" tabIndex={-1}
      onKeyDown={event => { if (event.key === "Escape") { event.stopPropagation(); onClose(); } }}>
      <div className="lh-shell">
        <header className="lh-header" {...dragHandlers("move")} onDoubleClick={event => { if (!(event.target as HTMLElement).closest("button")) resetGeometry(); }}
          title={narrow ? undefined : "拖动移动 · 双击复位"}>
          <div><span className="lh-eyebrow">LUMOS · COMPANION JOURNAL</span><h1>旅途手记<span aria-hidden="true">✦</span></h1></div>
          <div className="lh-actions"><button onClick={() => { setGeometry(null); saveGeometry(null); setExpanded(value => !value); }} aria-label={expanded ? "收回侧栏" : "展开手记"}>{expanded ? "收拢" : "展开"}</button><button onClick={onClose} aria-label="合上手记">×</button></div>
        </header>
        <div className="lh-body-grid">
          <nav className="lh-tabs" aria-label="手记章节">{pages.map(item => <button key={item.id} aria-current={page === item.id ? "page" : undefined} onClick={() => navigate(item.id)}>
            <Glyph name={item.id}/><span>{item.label}</span>{item.id === "journey" && unreadJourneys > 0 && <i className="lh-dot" aria-hidden="true"/>}
          </button>)}</nav>
          <div className="lh-main">
            <div className="lh-heading"><div><span>{pages.find(item => item.id === page)?.subtitle}</span><small>{doc?.character_id ?? "载入中"} · {loading ? "正在同步" : "保存在本机"}</small></div><button aria-label="刷新手记" disabled={busy || loading} onClick={() => { setError(""); void refresh(); }}>↻</button></div>
            {error && <div className="lh-error" role="alert">{error}</div>}
            {editor && !scopedEditor && <div className="lh-error">角色已切换。未保存的内容仍保留在原角色草稿中。</div>}
            {!snapshot ? <div className="lh-empty">{loading ? "正在翻开手记…" : "未能读取手记，请刷新重试。"}</div> : <div className="lh-content">
              {page === "now" && <section className={`lh-now${latestJourney ? " has-teaser" : ""}`}>
                <div className="lh-sky" data-phase={phaseKey}>
                  <div className="lh-time">{phases[phaseKey] && life?.time.phase ? phases[phaseKey] : life?.time.phase_description ?? "此刻"}</div>
                  <h2>今天，也在旅途中。</h2>
                  <p>{(life?.needs.dominant && needs[life.needs.dominant]) ?? life?.needs.hint ?? "在行囊中收好物品，把值得留下的片段记在这里。"}</p>
                </div>
                <div className="lh-state">
                  <div><small>活动</small><strong>{lifeActivityLabel(currentState?.activity)}</strong></div>
                  <div><small>心境</small><strong>{life ? lifeMoodLabel(currentState?.mood ?? life.emotion.mood) : "尚无记录"}</strong></div>
                  <div><small>精力</small><strong>{life ? lifeEnergyLabel(currentState?.energy_label ?? life.energy.label) : "尚无记录"}</strong>
                    {life && <span className="lh-meter" role="img" aria-label={`精力 ${Math.round(energyLevel * 100)}%`}><span style={{ width: `${energyLevel * 100}%` }}/></span>}</div>
                </div>
                {life && <small className="lh-muted">状态更新于 {date(currentState?.as_of ?? life.last_tick_at)}</small>}
                {latestJourney && <button className="lh-journey-teaser" onClick={() => { navigate("journey"); openJourney(latestJourney); }}>
                  <span className="lh-teaser-label">{latestJourney.read_at ? "最近的旅途" : "新的旅途手记"} · {latestJourney.scene_label}</span>
                  <span className="lh-teaser-text">{latestJourney.premise}</span>
                  {!latestJourney.read_at && <span className="lh-seal" aria-label="未读"><Glyph name="seal"/></span>}
                </button>}
                <div className="lh-index">{(["item", "memory", "setting"] as const).map(kind => <button key={kind} onClick={() => navigate(kind)}><Glyph name={kind}/><strong>{active.filter(e => e.kind === kind || kind === "setting" && e.kind === "place").length}</strong><span>{kind === "item" ? "行囊中的物品" : kind === "memory" ? "收藏的记忆" : "地点与设定"} →</span></button>)}</div>
                <h3>最近留下的片段</h3>{active.slice().sort((a, b) => b.updated_at.localeCompare(a.updated_at)).slice(0, 3).map(entry => <button className="lh-recent" key={entry.id} onClick={() => go(entry)}><span>{entry.title}</span><small>{kinds[entry.kind]} · {date(entry.updated_at)}</small></button>)}
                {!active.length && <p className="lh-muted">还没有手记。第一件物品、一个地点，或一句约定，都可以成为起点。</p>}
              </section>}
              {page === "journey" && <section className="lh-pages lh-journeys">
                <ol className="lh-timeline" aria-label="旅途手记列表">{journeys.map(item => <li key={item.id}>
                  <button className={selectedJourney?.id === item.id ? "is-selected" : ""} onClick={() => openJourney(item)} aria-current={selectedJourney?.id === item.id ? "true" : undefined}>
                    <small>{date(item.resumed_at)} · {item.scene_label}</small>
                    <strong>{item.premise}</strong>
                    {!item.read_at && <span className="lh-seal" aria-label="未读"><Glyph name="seal"/></span>}
                  </button></li>)}
                  {!journeys.length && <li className="lh-empty">伊蕾娜离开一段时间后，会把路上的见闻整理成手记，收在这里。</li>}
                </ol>
                <div className="lh-detail">{selectedJourney ? <article className="lh-journey">
                  <small className="lh-eyebrow">{selectedJourney.scene_label} · {away(selectedJourney.last_observed_at, selectedJourney.resumed_at)}</small>
                  <h2>{date(selectedJourney.last_observed_at)} — {date(selectedJourney.resumed_at)}</h2>
                  <p className="lh-muted">{selectedJourney.endpoint
                    ? `旅途结束时 · ${lifeMoodLabel(selectedJourney.endpoint.mood)} · ${lifeEnergyLabel(selectedJourney.endpoint.energy_label)}（${Math.round(selectedJourney.endpoint.energy_basis_points / 100)}%） · ${lifeActivityLabel(selectedJourney.endpoint.activity)}`
                    : "这页未记录当时的状态。"}</p>
                  <p className="lh-body">{selectedJourney.premise}</p>
                  <ol className="lh-beats">{journeyScenes(selectedJourney).slice(1, -1).map(scene => <li key={scene.label}><span>{scene.label}</span><p>{scene.text}</p></li>)}</ol>
                  <blockquote className="lh-lingering">{selectedJourney.lingering_thought}</blockquote>
                  <small className="lh-muted">一段可能的旅途：在不在一起的时间里推想而成，不是行动记录。</small>
                </article> : journeys.length > 0 && <div className="lh-empty">选一页旅途，慢慢翻阅。</div>}</div>
              </section>}
              {page === "history" && <section className="lh-history"><p className="lh-muted">共 {snapshot.total_changes} 次修改，显示最近 100 次。配图记录保留在各条目中。</p>{doc?.history.map((change, index) => <article key={`${change.at}-${index}`}><time>{date(change.at)}</time><h3>{change.after?.title ?? change.before?.title}</h3><p>{change.action === "save" ? change.before ? "修正了条目" : "写下了新条目" : change.action === "locked" ? change.after?.locked ? "锁定了条目" : "解锁了条目" : change.after?.archived ? "收进了归档" : "从归档恢复"} · 用户手动操作</p><details><summary>查看改动</summary>{change.before && <p><b>之前</b> · {change.before.body || "（无正文）"} {change.before.kind === "item" && `×${change.before.quantity}`}</p>}<p><b>之后</b> · {change.after?.body || "（无正文）"} {change.after?.kind === "item" && `×${change.after.quantity}`}</p><small>关联：{change.before?.links.length ?? 0} → {change.after?.links.length ?? 0}</small></details></article>)}{!doc?.history.length && <div className="lh-empty">每一次保存都会在这里留下足迹。</div>}</section>}
              {["item", "memory", "setting"].includes(page) && <>
                <div className="lh-toolbar"><input aria-label="搜索手记" placeholder="寻找一个片段…" value={filter} onChange={e => setFilter(e.target.value)}/><button className="lh-primary" disabled={busy} onClick={() => beginEdit(empty(page as EntryKind))}>＋ 新条目</button></div>
                <div className="lh-filters">{page === "memory" && <select aria-label="记忆分类筛选" value={group} onChange={e => setGroup(e.target.value)}><option value="">所有记忆</option>{Object.entries(groups).map(([id, label]) => <option value={id} key={id}>{label}</option>)}</select>}<label><input type="checkbox" checked={archived} onChange={e => { setArchived(e.target.checked); setSelected(null); }}/>查看归档</label></div>
                <div className="lh-pages"><div className="lh-list">{visible.map(entry => <button className={current?.id === entry.id ? "is-selected" : ""} key={entry.id} onClick={() => go(entry)}><small>{entry.kind === "memory" ? groups[entry.group] : kinds[entry.kind]}{entry.locked ? " · 已锁定" : ""}</small><strong>{entry.title}{entry.kind === "item" && <em>×{entry.quantity}</em>}</strong><p>{entry.body || "还没有写下描述"}</p></button>)}{!visible.length && <div className="lh-empty">{filter ? "没有找到这个片段。" : archived ? "归档里还没有条目。" : "这一页还空着，写下第一条吧。"}</div>}</div>
                <div className="lh-detail">{scopedEditor ? <form onSubmit={event => { event.preventDefault(); void run(async () => {
                  const next = await editHandbook(scopedEditor.character, scopedEditor.revision, scopedEditor.draft);
                  setSnapshot(next); setEditor(null);
                  const saved = next.document.entries.find(e => e.id === scopedEditor.draft.id) ?? next.document.entries[next.document.entries.length - 1];
                  if (saved) go(saved);
                }); }}>
                  <h2>{scopedEditor.draft.id ? "修正这一页" : "写下新条目"}</h2>
                  {(page === "setting" || ["setting", "place"].includes(scopedEditor.draft.kind)) && <label>条目类型<select value={scopedEditor.draft.kind} onChange={e => setEditor({ ...scopedEditor, draft: { ...scopedEditor.draft, kind: e.target.value as EntryKind } })}><option value="setting">固定设定</option><option value="place">地点</option></select></label>}
                  <label>标题<input required maxLength={80} value={scopedEditor.draft.title} onChange={e => setEditor({ ...scopedEditor, draft: { ...scopedEditor.draft, title: e.target.value } })}/></label>
                  <label>内容<textarea rows={5} maxLength={6000} value={scopedEditor.draft.body} onChange={e => setEditor({ ...scopedEditor, draft: { ...scopedEditor.draft, body: e.target.value } })}/></label>
                  {scopedEditor.draft.kind === "item" && <label>数量<input type="number" min={0} max={9999} required value={scopedEditor.draft.quantity} onChange={e => setEditor({ ...scopedEditor, draft: { ...scopedEditor.draft, quantity: Number(e.target.value) } })}/></label>}
                  {scopedEditor.draft.kind === "memory" && <label>记忆分类<select value={scopedEditor.draft.group} onChange={e => setEditor({ ...scopedEditor, draft: { ...scopedEditor.draft, group: e.target.value } })}>{Object.entries(groups).map(([id, label]) => <option key={id} value={id}>{label}</option>)}</select></label>}
                  <fieldset><legend>关联物品、记忆或地点</legend>{entries.filter(e => e.id !== scopedEditor.draft.id && (!e.archived || scopedEditor.draft.links.includes(e.id))).map(entry => <label key={entry.id} className="lh-check"><input type="checkbox" checked={scopedEditor.draft.links.includes(entry.id)} onChange={e => setEditor({ ...scopedEditor, draft: { ...scopedEditor.draft, links: e.target.checked ? [...scopedEditor.draft.links, entry.id] : scopedEditor.draft.links.filter(id => id !== entry.id) } })}/>{entry.title} <small>{kinds[entry.kind]}{entry.archived ? " · 已归档" : ""}</small></label>)}{entries.length === 0 && <small>创建更多条目后，即可把它们连接起来。</small>}</fieldset>
                  {scopedEditor.revision !== doc?.revision && <p className="lh-muted">手记有新变化。请核对后<button type="button" onClick={() => doc && setEditor({ ...scopedEditor, revision: doc.revision })}>以当前版本保存这份草稿</button>。</p>}
                  <div className="lh-actions"><button type="submit" className="lh-primary" disabled={busy || scopedEditor.revision !== doc?.revision}>{busy ? "保存中…" : "保存条目"}</button><button type="button" onClick={() => setEditor(null)}>取消编辑</button></div>
                </form> : current ? <article>
                  <small className="lh-eyebrow">{kinds[current.kind]}{current.archived ? " · 已归档" : ""}</small><h2>{current.title}</h2>
                  <p className="lh-body">{current.body || "还没有补充描述。"}</p>
                  <small className="lh-muted">{current.source_ref ? "整理自 Memora，原始记录独立保留" : "用户手动记录"} · {date(current.updated_at)}</small>
                  {current.source_ref && <details className="lh-source"><summary>查看原始记忆</summary><p>{snapshot.sources.find(s => s.id === current.source_ref)?.body ?? "原始记录已不在当前记忆列表中，整理后的手记仍保留。"}</p></details>}
                  <div className="lh-actions lh-entry-actions"><button disabled={busy || current.locked || current.archived} onClick={() => beginEdit(entryDraft(current))}>编辑</button><button disabled={busy} onClick={() => void setFlag(current, "locked", !current.locked)}>{current.locked ? "解锁" : "锁定"}</button><button disabled={busy || current.locked} onClick={() => void setFlag(current, "archived", !current.archived)}>{current.archived ? "恢复" : "归档"}</button></div>
                  {current.links.length > 0 && <section className="lh-links"><h3>这一页连着…</h3>{current.links.map(id => { const linked = entries.find(e => e.id === id); return linked ? <button key={id} onClick={() => go(linked)}>{kinds[linked.kind]} · {linked.title}{linked.archived ? "（已归档）" : ""} ↗</button> : null; })}</section>}
                  <section className="lh-illustration"><div className="lh-section-heading"><h3>为这个片段留一幅画</h3><span>ILLUSTRATION</span></div>
                  <p className="lh-muted">{snapshot.image_model ? `使用 ${snapshot.image_model}` : "在魔力回路中选择图片生成模型后，即可配图。"}</p>
                  {imagePrompt === null ? <button disabled={busy || pending || current.archived || !snapshot.image_model} onClick={() => { setImageRequest(null); setImagePrompt(`为「${current.title}」绘制一幅安静的手记插图。\n${current.body}\n风格：银灰、柔和的紫色和少量金色，细腻的绘本质感，不要文字。`); }}>{drawingJobs.some(job => job.status === "finished") ? "绘制另一个版本" : "准备配图"}</button> : <div><label>发给生图模型的描述<textarea rows={5} maxLength={12000} value={imagePrompt} onChange={e => { setImageRequest(null); setImagePrompt(e.target.value); }}/></label><p className="lh-muted">只发送上面的描述。配图是视觉演绎，不会写回记忆事实。新生成可能计费，失败不会自动重试。</p><div className="lh-actions"><button className="lh-primary" disabled={busy || pending || !imagePrompt.trim()} onClick={() => void run(async () => {
                    if (!doc) return;
                    const request = imageRequest ?? newClientProtocolId("handbook_image"); setImageRequest(request);
                    await illustrateHandbook(doc.character_id, current.id, imagePrompt, request);
                    setImagePrompt(null); setImageRequest(null); await refresh();
                  })}>{imageRequest ? "查询这次请求" : "生成并保存"}</button><button onClick={() => setImagePrompt(null)}>收起</button></div></div>}
                  {drawingJobs.map(job => <Drawing key={job.request_id} job={job}/>)}
                  </section>
                </article> : <div className="lh-empty">翻开左侧的一页，查看它的故事与关联。</div>}</div></div>
                {page === "memory" && !archived && <section className="lh-sources">
                  <div className="lh-section-heading"><h3>从已有记忆中整理 <small>{sources.length}</small></h3><button type="button" aria-expanded={sourcesOpen} onClick={() => setSourcesOpen(value => !value)}>{sourcesOpen ? "收起" : "展开"}</button></div>
                  <p className="lh-muted">来自 Memora 的用户事实和共同经历。运行日志与自检记录不算作记忆，不会出现在这里。</p>
                  {curatedCount > 0 && <label className="lh-check"><input type="checkbox" checked={showCurated} onChange={e => setShowCurated(e.target.checked)}/>显示已整理的 {curatedCount} 条</label>}
                  {snapshot.source_error && <p role="alert">原始记忆暂时不可用：{snapshot.source_error}</p>}
                  {sourcesOpen && <div className="lh-source-list">{sources.map(source => <article key={source.id} className={source.curated ? "is-curated" : ""}><small>{source.label} · {date(source.at)}</small><p>{source.body}</p>{source.curated ? <span className="lh-muted">已在手记中</span> : <button disabled={busy} onClick={() => beginEdit({ ...empty("memory"), title: source.body.slice(0, 36), body: source.body.slice(0, 6000), group: source.group, source_ref: source.id })}>整理进手记</button>}</article>)}
                  {!sources.length && !snapshot.source_error && <p className="lh-muted">{curatedCount ? "所有记忆都已整理进手记。" : "暂时没有可整理的记忆，也可以手动写下。"}</p>}</div>}
                </section>}
              </>}
            </div>}
          </div>
        </div>
        <footer className="lh-footer"><span>✦ 留下的，都有来处</span><span>{pending ? "插图正在绘制 · 可以合上手记" : unreadJourneys ? `${unreadJourneys} 页旅途未读` : "Lumos"}</span></footer>
      </div>
      {!narrow && <>
        {(["n", "e", "s", "w", "se", "sw"] as const).map(mode => <div key={mode} className={`lh-resize lh-resize-${mode}`} aria-hidden="true" {...dragHandlers(mode)}/>)}
        <button type="button" className="lh-grip" aria-label="调整手记大小" title="拖动或用方向键调整大小 · 双击标题栏复位" onKeyDown={nudge} {...dragHandlers("se")}>
          <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M11 5 5 11M11 8.5 8.5 11"/></svg>
        </button>
      </>}
    </InteractiveSurface>
    {/* While a gesture is active, keep the whole window interactive so the
        native click-through layer cannot drop the drag outside the panel. */}
    {drag && <InteractiveSurface regionId="lumos_handbook_drag" className="lh-drag-shield" style={{ cursor: cursors[drag.mode] }} aria-hidden="true"/>}
  </>, document.body);
}

function Drawing({ job }: { job: DrawingJob }) {
  const [broken, setBroken] = useState(false);
  return <figure className="lh-drawing">
    {job.status === "finished" && job.drawing && !broken ? <img src={convertFileSrc(job.drawing.image_path)} alt="此条目的生成插图" loading="lazy" onError={() => setBroken(true)}/> : <p role="status">{job.status === "running" ? "正在绘制，可以继续翻阅…" : broken ? "图片文件暂时无法读取，生成记录仍然保留。" : job.error ?? "未能完成这幅画。"}</p>}
    <figcaption>{date(job.created_at)} · {job.model} · {job.status === "finished" ? "生成插图" : job.status === "running" ? "绘制中" : "未完成"}</figcaption>
    <details><summary>绘图记录</summary><p>{job.prompt}</p>{job.drawing && <small>{job.drawing.image_path}</small>}</details>
  </figure>;
}
