import { isDismissKey } from "../Service/companionKeys";
import { useStardustChatHandoff } from "../Service/useStardustChatHandoff";
import { requestStardustChatOpen } from "../Service/stardustChatOpen";
import { Suspense, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { Button } from "./ui/button";
import WindowControls from "./WindowControls";
import StardustRail from "./stardust/StardustRail";
import StardustCommandPalette from "./stardust/StardustCommandPalette";
import {
  STARDUST_AREAS,
  STARDUST_MODULES,
  STARDUST_VIEWS,
  findStardustArea,
  findStardustModule,
} from "./stardust/moduleRegistry";

export interface DialoguePlatformModel { show: boolean; }
export interface DialoguePlatformActions { onClose: () => void | Promise<void>; }
interface Props { actions: DialoguePlatformActions; model: DialoguePlatformModel; }

/** "home", an area id or a module id; areas, modules and views come from the registry. */
type PlatformView = string;

const areaOfView = (view: PlatformView) => findStardustArea(view)?.id ?? findStardustModule(view)?.area ?? null;
const headingForView = (view: PlatformView): [string, string] => {
  const place = findStardustArea(view) ?? findStardustModule(view);
  return place ? [place.name, place.description] : ["Stardust", "对话、创作与探索"];
};
/** Where Back and Escape lead: a module returns to its area, an area to home. */
const parentOfView = (view: PlatformView): PlatformView => findStardustModule(view)?.area ?? "home";
const firstModuleOfView = (key: string) => STARDUST_MODULES.find((module) => module.view.key === key)!.id;
const keptAliveViews = new Set(STARDUST_MODULES.filter((module) => module.keepAlive).map((module) => module.view.key));
const lockingViews = new Set(STARDUST_MODULES.filter((module) => module.lockNavigationWhileBusy).map((module) => module.view.key));
const locksNavigation = (busy: ReadonlySet<string>) => [...busy].some((key) => lockingViews.has(key));

export default function DialoguePlatform({ actions, model }: Props) {
  const [view, setView] = useState<PlatformView>("home");
  // Kept-alive views mount on first visit; the last module shown by each view.
  const [visited, setVisited] = useState<ReadonlySet<string>>(() => new Set());
  const [viewModules, setViewModules] = useState<Readonly<Record<string, string>>>({});
  // Busy views: the ref serves native and keyboard listeners, the state renders locks.
  const busyRef = useRef<ReadonlySet<string>>(new Set());
  const [busyViews, setBusyViews] = useState<ReadonlySet<string>>(() => new Set());
  const busyHandlers = useMemo(() => Object.fromEntries(STARDUST_VIEWS.map(({ key }) => [key, (busy: boolean) => {
    if (busyRef.current.has(key) === busy) return;
    const next = new Set(busyRef.current);
    if (busy) next.add(key); else next.delete(key);
    busyRef.current = next;
    setBusyViews(next);
  }])), []);
  const [closeError, setCloseError] = useState("");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const navigationLocked = locksNavigation(busyViews);
  useEffect(() => {
    let disposed = false, unlisten: (() => void) | undefined;
    void getCurrentWebviewWindow().onCloseRequested((event) => {
      if (busyRef.current.size === 0) return;
      event.preventDefault();
    }).then((cleanup) => { if (disposed) cleanup(); else unlisten = cleanup; }).catch((error) => { if (!disposed) console.warn("Stardust: failed to register close guard:", error); });
    return () => { disposed = true; unlisten?.(); };
  }, []);
  useEffect(() => {
    if (!model.show) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setPaletteOpen((current) => !current);
        return;
      }
      // An open menu or popover handles its own Escape first.
      if (event.defaultPrevented || !isDismissKey(event)) return;
      event.preventDefault();
      if (busyRef.current.size > 0) { event.stopImmediatePropagation(); return; }
      if (view === "home") void closePlatform();
      else setView(parentOfView(view));
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [actions.onClose, model.show, view]);
  const navigate = (next: PlatformView) => {
    if (locksNavigation(busyRef.current)) return;
    const module = findStardustModule(next);
    if (module) {
      const key = module.view.key;
      if (module.keepAlive) setVisited((previous) => previous.has(key) ? previous : new Set(previous).add(key));
      setViewModules((previous) => previous[key] === module.id ? previous : { ...previous, [key]: module.id });
    }
    setView(next);
  };
  const closePlatform = async () => {
    if (busyRef.current.size > 0) return;
    setCloseError("");
    try { await actions.onClose(); }
    catch (error) { setCloseError(`关闭窗口失败：${String(error)}`); }
  };
  const handoff = useStardustChatHandoff(!model.show || busyViews.size > 0, (request) => {
    if (!model.show || busyRef.current.size > 0) return false;
    requestStardustChatOpen(request); navigate(firstModuleOfView(request.purpose)); setPaletteOpen(false); return true;
  });
  if (!model.show) return null;
  const [title, subtitle] = headingForView(view), area = areaOfView(view), activeModule = findStardustModule(view);
  const closeLocked = busyViews.size > 0;
  const handleContextMenu = (e: React.MouseEvent) => {
    const target = e.target as HTMLElement | null;
    const isEditable = target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);
    if (!isEditable) {
      e.preventDefault();
    }
  };
  return <div data-stardust-frame data-conversation-navigation-locked={navigationLocked ? "true" : undefined} onContextMenu={handleContextMenu} className="flex h-full w-full flex-col overflow-hidden rounded-2xl border border-[var(--elaina-border-glass)] bg-[#08050f] font-sans text-[var(--elaina-text-main)] pointer-events-auto">
    <header className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-violet-300/15 bg-gradient-to-r from-[#120824] via-[#160a2b] to-[#120824] px-4 py-3 select-none backdrop-blur-xl sm:px-6" data-tauri-drag-region>
      <div className="flex items-center gap-2.5 min-w-0" data-tauri-drag-region>
        <div className="flex h-8 w-8 items-center justify-center rounded-xl border border-violet-300/25 bg-violet-600/20 text-sm font-bold text-violet-200 shadow-[0_0_12px_rgba(124,58,237,0.3)] select-none">✦</div>
        <div className="min-w-0" data-tauri-drag-region>
          <h3 className="truncate font-serif text-base font-bold tracking-wide bg-gradient-to-r from-violet-100 via-[#fff8dc] to-violet-200 bg-clip-text text-transparent" data-tauri-drag-region>{view === "home" ? title : `Stardust · ${title}`}</h3>
          <p className="mt-0.5 truncate text-[11px] text-violet-300/60" data-tauri-drag-region>{subtitle}</p>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-2" data-no-drag>
        {view !== "home" && area !== "workshop" && <Button data-conversation-navigation="back" disabled={navigationLocked} onClick={() => navigate(parentOfView(view))}>↩ {activeModule ? `返回${findStardustArea(activeModule.area)?.name}` : "返回首页"}</Button>}
        <Button variant="ghost" size="sm" aria-label="命令面板" title="命令面板 (Ctrl+K)" data-stardust-palette-open onClick={() => setPaletteOpen(true)}>⌕ <span className="text-[10px] text-ink-subtle">Ctrl K</span></Button>
        <WindowControls onQuit={closePlatform} closeDisabled={closeLocked} closeNavigation="close" closeLabel={closeLocked ? "当前操作完成后可关闭 Stardust" : "关闭 Stardust"} closeTitle={closeLocked ? "正在处理操作，请稍候" : "关闭 Stardust"} />
      </div>
    </header>
    <StardustCommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} onNavigate={navigate} />
    {closeError && <p data-stardust-close-error role="status" aria-live="polite" className="shrink-0 border-b border-rose-300/20 px-6 py-2 text-xs text-rose-200">{closeError}</p>}
    {handoff.error && <div role="alert" className="shrink-0 border-b border-rose-300/20 px-6 py-2 text-xs text-rose-200">{handoff.error} <Button size="sm" onClick={handoff.retry}>重连话题接收</Button></div>}
    {handoff.waiting && <p role="status" className="shrink-0 px-6 py-2 text-xs text-violet-200">当前操作结束后将打开快速提问的话题。</p>}
    <div className="flex min-h-0 min-w-0 flex-1 overflow-hidden">
    {area === "workshop" && <StardustRail area={area} view={view} locked={navigationLocked} onNavigate={navigate} />}
    <div data-stardust-workspace={view} className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {view === "home" && <main className="relative flex min-h-0 flex-1 flex-col items-center justify-center overflow-y-auto bg-[radial-gradient(ellipse_at_top,rgba(124,58,237,0.18),transparent_50%),radial-gradient(ellipse_at_bottom,rgba(248,216,122,0.05),transparent_60%)] p-5 sm:p-8"><div className="grid w-full max-w-4xl gap-6 sm:grid-cols-2">{STARDUST_AREAS.map((item) => <button key={item.id} type="button" data-stardust-area-card={item.id} data-stardust-navigation={item.id} onClick={() => navigate(item.id)} className="group relative overflow-hidden min-h-60 rounded-3xl border border-violet-300/25 bg-gradient-to-br from-violet-950/45 via-[#180e2e]/70 to-[#0e071c]/90 p-8 text-left transition-all duration-300 hover:-translate-y-1 hover:border-violet-300/50 hover:shadow-[0_16px_36px_rgba(124,58,237,0.3),0_0_24px_rgba(248,216,122,0.12)]"><div className="pointer-events-none absolute -right-10 -top-10 h-36 w-36 rounded-full bg-violet-600/15 blur-2xl group-hover:bg-violet-500/25 transition-all duration-500" /><div className="flex h-14 w-14 items-center justify-center rounded-2xl border border-violet-300/20 bg-violet-500/15 text-3xl text-violet-200 shadow-[0_0_16px_rgba(124,58,237,0.25)] group-hover:scale-110 group-hover:border-violet-300/40 group-hover:text-amber-200 transition-all duration-300">{item.icon}</div><h4 className="mt-5 font-serif text-2xl font-bold tracking-wide text-transparent bg-clip-text bg-gradient-to-r from-violet-100 via-[#fff8dc] to-violet-200">{item.name}</h4><p className="mt-3 text-sm leading-7 text-zinc-400 group-hover:text-zinc-300 transition-colors">{item.description}</p><p className="mt-6 flex items-center gap-1.5 text-xs font-semibold text-violet-300 group-hover:text-amber-200 transition-colors"><span>进入{item.name}</span><span className="group-hover:translate-x-1 transition-transform">→</span></p></button>)}</div></main>}
      {findStardustArea(view) && <main className="min-h-0 flex-1 overflow-y-auto p-5 sm:p-8"><div data-stardust-area-grid={view} className="mx-auto grid w-full max-w-5xl gap-5 sm:grid-cols-2 lg:grid-cols-3">{STARDUST_MODULES.filter((module) => module.area === view).map((module) => <button key={module.id} type="button" data-stardust-tool-card={module.id} data-stardust-navigation={module.id} onClick={() => navigate(module.id)} className="group relative overflow-hidden min-h-44 rounded-3xl border border-violet-300/20 bg-gradient-to-br from-violet-950/40 via-[#160c2b]/60 to-[#0e071c]/85 p-6 text-left transition-all duration-300 hover:-translate-y-1 hover:border-violet-300/45 hover:shadow-[0_12px_28px_rgba(124,58,237,0.25),0_0_16px_rgba(248,216,122,0.1)]"><div className="pointer-events-none absolute -right-8 -top-8 h-24 w-24 rounded-full bg-violet-600/10 blur-xl group-hover:bg-violet-500/20 transition-all" /><div className="flex h-11 w-11 items-center justify-center rounded-xl border border-violet-300/20 bg-violet-500/15 text-2xl text-violet-200 shadow-[0_0_12px_rgba(124,58,237,0.2)] group-hover:scale-105 group-hover:text-amber-200 transition-transform">{module.icon}</div><h4 className="mt-4 font-serif text-base font-semibold tracking-wide text-violet-100 group-hover:text-[#fff8dc] transition-colors">{module.name}</h4><p className="mt-2.5 text-xs leading-6 text-zinc-400 group-hover:text-zinc-300 transition-colors">{module.description}</p></button>)}</div></main>}
      {STARDUST_VIEWS.map(({ key, Component }) => {
        const shown = activeModule?.view.key === key;
        if (!shown && !(keptAliveViews.has(key) && visited.has(key))) return null;
        return <div key={key} data-stardust-module-view={key} hidden={!shown} className="min-h-0 flex-1 overflow-hidden">
          <Suspense fallback={<p role="status" className="p-6 text-xs text-violet-200/70">正在载入…</p>}>
            <Component moduleId={viewModules[key] ?? firstModuleOfView(key)} onBusyChange={busyHandlers[key]} />
          </Suspense>
        </div>;
      })}
    </div>
    </div>
  </div>;
}
