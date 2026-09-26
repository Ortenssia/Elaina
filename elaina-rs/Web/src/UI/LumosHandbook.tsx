import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { convertFileSrc } from "@tauri-apps/api/core";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import { listenObjectEvents } from "../Service/eventBus";
import { newClientProtocolId } from "../Service/commandBus";
import { editHandbook, entryDraft, flagHandbook, illustrateHandbook, readHandbook,
  type HandbookDraft, type HandbookEntry, type HandbookSnapshot, type EntryKind, type DrawingJob } from "../Service/lumosHandbook";
import "./LumosHandbook.css";

type Page = "now" | "item" | "memory" | "setting" | "history";
const pages: { id: Page; label: string; subtitle: string }[] = [
  { id: "now", label: "此刻", subtitle: "旅途正在继续" }, { id: "item", label: "行囊", subtitle: "随身携带的故事" },
  { id: "memory", label: "记忆", subtitle: "值得留下的片段" }, { id: "setting", label: "世界", subtitle: "地点与固定设定" },
  { id: "history", label: "足迹", subtitle: "每一次改变都有来处" },
];
const kinds: Record<EntryKind, string> = { item: "物品", memory: "记忆", setting: "设定", place: "地点" };
const groups: Record<string, string> = { shared: "共同经历", user: "关于你", promise: "约定" };
const date = (value: string) => { const time = new Date(value); return Number.isNaN(time.valueOf()) ? value : time.toLocaleString("zh-CN", { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" }); };
const empty = (kind: EntryKind): HandbookDraft => ({ id: "", kind, title: "", body: "", group: "shared", quantity: 1, links: [], source_ref: null });

export default function LumosHandbook({ open, onClose, anchor }: {
  open: boolean; onClose: () => void; anchor?: { left: number; right: number; top: number };
}) {
  const [snapshot, setSnapshot] = useState<HandbookSnapshot | null>(null);
  const [page, setPage] = useState<Page>("now");
  const [expanded, setExpanded] = useState(false);
  const [selected, setSelected] = useState<string | null>(null);
  const [editor, setEditor] = useState<{ draft: HandbookDraft; revision: number; character: string } | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(false);
  const [archived, setArchived] = useState(false);
  const [filter, setFilter] = useState("");
  const [group, setGroup] = useState("");
  const [imagePrompt, setImagePrompt] = useState<string | null>(null);
  const [imageRequest, setImageRequest] = useState<string | null>(null);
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
    window.addEventListener("keydown", dismiss, true);
    return () => { window.removeEventListener("keydown", dismiss, true); previous?.focus({ preventScroll: true }); };
  }, [open]);

  const doc = snapshot?.document;
  const entries = doc?.entries ?? [];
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

  if (!open) return null;
  const panelWidth = Math.min(428, window.innerWidth - 32);
  const panelHeight = Math.min(790, window.innerHeight - 64);
  const sidePosition = !expanded && anchor && window.innerWidth >= 480 ? {
    left: anchor.left - panelWidth - 20 >= 16 ? anchor.left - panelWidth - 20
      : anchor.right + panelWidth + 36 <= window.innerWidth ? anchor.right + 20 : 16,
    top: Math.max(16, Math.min(anchor.top, window.innerHeight - panelHeight - 16)),
  } : undefined;
  const visible = entries.filter(entry => entry.archived === archived && (page === "setting" ? ["setting", "place"].includes(entry.kind) : entry.kind === page)
    && (!group || entry.group === group) && `${entry.title} ${entry.body}`.toLowerCase().includes(filter.toLowerCase()));
  return createPortal(<InteractiveSurface regionId="lumos_handbook" elementRef={region}
    className={`lumos-handbook ${expanded ? "is-expanded" : ""}`} style={sidePosition} role="dialog" aria-label="Lumos 旅途手记" tabIndex={-1}
    onKeyDown={event => { if (event.key === "Escape") { event.stopPropagation(); onClose(); } }}>
    <header className="lh-header">
      <div><span className="lh-eyebrow">LUMOS · COMPANION JOURNAL</span><h1>旅途手记<span>✦</span></h1></div>
      <div className="lh-actions"><button onClick={() => setExpanded(value => !value)} aria-label={expanded ? "收回侧栏" : "展开手记"}>{expanded ? "收拢" : "展开"}</button><button onClick={onClose} aria-label="合上手记">×</button></div>
    </header>
    <nav className="lh-tabs" aria-label="手记章节">{pages.map(item => <button key={item.id} aria-current={page === item.id ? "page" : undefined} onClick={() => navigate(item.id)}>{item.label}</button>)}</nav>
    <div className="lh-heading"><div><span>{pages.find(item => item.id === page)?.subtitle}</span><small>{doc?.character_id ?? "载入中"} · {loading ? "正在同步" : "保存在本机"}</small></div><button aria-label="刷新手记" disabled={busy || loading} onClick={() => { setError(""); void refresh(); }}>↻</button></div>
    {error && <div className="lh-error" role="alert">{error}</div>}
    {editor && !scopedEditor && <div className="lh-error">角色已切换。未保存的内容仍保留在原角色草稿中。</div>}
    {!snapshot ? <div className="lh-empty">{loading ? "正在翻开手记…" : "未能读取手记，请刷新重试。"}</div> : <div className="lh-content">
      {page === "now" && <section className="lh-now">
        <div className="lh-time">{snapshot.life?.time.phase_description ?? "此刻"}</div>
        <h2>今天，也在旅途中。</h2>
        <p>{snapshot.life?.needs.hint ?? "在行囊中收好物品，把值得留下的片段记在这里。"}</p>
        <div className="lh-state"><div><small>心境</small><strong>{snapshot.life?.emotion.mood ?? "尚无记录"}</strong></div><div><small>精力</small><strong>{snapshot.life?.energy.label ?? "尚无记录"}</strong></div></div>
        {snapshot.life && <small className="lh-muted">状态更新于 {date(snapshot.life.last_tick_at)}</small>}
        <div className="lh-index">{(["item", "memory", "setting"] as const).map(kind => <button key={kind} onClick={() => navigate(kind)}><strong>{active.filter(e => e.kind === kind || kind === "setting" && e.kind === "place").length.toString().padStart(2, "0")}</strong><span>{kind === "item" ? "行囊中的物品" : kind === "memory" ? "收藏的记忆" : "地点与设定"} →</span></button>)}</div>
        <h3>最近留下的片段</h3>{active.slice().sort((a, b) => b.updated_at.localeCompare(a.updated_at)).slice(0, 3).map(entry => <button className="lh-recent" key={entry.id} onClick={() => go(entry)}><span>{entry.title}</span><small>{kinds[entry.kind]} · {date(entry.updated_at)}</small></button>)}
        {!active.length && <p className="lh-muted">还没有手记。第一件物品、一个地点，或一句约定，都可以成为起点。</p>}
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
        {page === "memory" && !archived && <section className="lh-sources"><h3>从已有记忆中整理</h3><p className="lh-muted">将片段整理进手记，保留来源。这里的修改不会覆盖原始记忆。</p>{snapshot.source_error && <p role="alert">原始记忆暂时不可用：{snapshot.source_error}</p>}{snapshot.sources.map(source => <article key={source.id}><small>{source.label} · {date(source.at)}</small><p>{source.body}</p><button disabled={busy} onClick={() => beginEdit({ ...empty("memory"), title: source.body.slice(0, 36), body: source.body.slice(0, 6000), group: source.group, source_ref: source.id })}>整理进手记</button></article>)}{!snapshot.sources.length && !snapshot.source_error && <p className="lh-muted">暂时没有可整理的记忆，也可以手动写下。</p>}</section>}
      </>}
    </div>}
    <footer className="lh-footer"><span>✦ 留下的，都有来处</span><span>{pending ? "插图正在绘制 · 可以合上手记" : "Lumos"}</span></footer>
  </InteractiveSurface>, document.body);
}

function Drawing({ job }: { job: DrawingJob }) {
  const [broken, setBroken] = useState(false);
  return <figure className="lh-drawing">
    {job.status === "finished" && job.drawing && !broken ? <img src={convertFileSrc(job.drawing.image_path)} alt="此条目的生成插图" loading="lazy" onError={() => setBroken(true)}/> : <p role="status">{job.status === "running" ? "正在绘制，可以继续翻阅…" : broken ? "图片文件暂时无法读取，生成记录仍然保留。" : job.error ?? "未能完成这幅画。"}</p>}
    <figcaption>{date(job.created_at)} · {job.model} · {job.status === "finished" ? "生成插图" : job.status === "running" ? "绘制中" : "未完成"}</figcaption>
    <details><summary>绘图记录</summary><p>{job.prompt}</p>{job.drawing && <small>{job.drawing.image_path}</small>}</details>
  </figure>;
}
