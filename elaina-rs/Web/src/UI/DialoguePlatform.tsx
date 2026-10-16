import { isDismissKey } from "../Service/companionKeys";
import { useStardustChatHandoff } from "../Service/useStardustChatHandoff";
import { requestStardustChatOpen } from "../Service/stardustChatOpen";
import { Suspense, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { Button } from "./ui/button";
import { StardustIcon } from "./ui/stardust-icons";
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
  return <div data-stardust-frame data-conversation-navigation-locked={navigationLocked ? "true" : undefined} onContextMenu={handleContextMenu} className="flex h-full w-full flex-col overflow-hidden rounded-2xl border border-line bg-[#0d0d10] font-sans text-ink pointer-events-auto">
    <header className="flex h-12 shrink-0 items-center justify-between gap-3 border-b border-line bg-[#111115] px-4 select-none" data-tauri-drag-region>
      <div className="flex min-w-0 items-center gap-2.5" data-tauri-drag-region>
        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-line-strong bg-accent-soft text-violet-300 select-none">
          <StardustIcon glyph="✦" className="h-3.5 w-3.5" />
        </div>
        <div className="flex min-w-0 items-baseline gap-2.5" data-tauri-drag-region>
          <h3 className="truncate font-sans text-sm font-semibold tracking-tight text-ink" data-tauri-drag-region>{view === "home" ? title : `Stardust · ${title}`}</h3>
          <p className="hidden truncate text-xs text-ink-subtle sm:block" data-tauri-drag-region>{subtitle}</p>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-2" data-no-drag>
        {view !== "home" && area !== "workshop" && <Button size="sm" data-conversation-navigation="back" disabled={navigationLocked} onClick={() => navigate(parentOfView(view))}><StardustIcon glyph="back" className="h-3.5 w-3.5" /><span>{activeModule ? `返回${findStardustArea(activeModule.area)?.name}` : "返回首页"}</span></Button>}
        <Button variant="secondary" size="sm" aria-label="命令面板" title="命令面板 (Ctrl+K)" data-stardust-palette-open onClick={() => setPaletteOpen(true)} className="h-7 gap-2 px-2.5 text-ink-muted hover:text-ink">
          <StardustIcon glyph="⌕" className="h-3.5 w-3.5 text-ink-subtle" />
          <span className="text-[11px] font-normal text-ink-subtle">搜索或跳转</span>
          <kbd className="rounded border border-line bg-black/30 px-1.5 py-0.5 font-sans text-[10px] text-ink-subtle">Ctrl K</kbd>
        </Button>
        <WindowControls onQuit={closePlatform} closeDisabled={closeLocked} closeNavigation="close" closeLabel={closeLocked ? "当前操作完成后可关闭 Stardust" : "关闭 Stardust"} closeTitle={closeLocked ? "正在处理操作，请稍候" : "关闭 Stardust"} />
      </div>
    </header>
    <StardustCommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} onNavigate={navigate} />
    {closeError && <p data-stardust-close-error role="status" aria-live="polite" className="shrink-0 border-b border-rose-500/20 bg-rose-950/20 px-6 py-2 text-xs text-rose-200">{closeError}</p>}
    {handoff.error && <div role="alert" className="shrink-0 border-b border-rose-500/20 bg-rose-950/20 px-6 py-2 text-xs text-rose-200">{handoff.error} <Button size="sm" onClick={handoff.retry}>重连话题接收</Button></div>}
    {handoff.waiting && <p role="status" className="shrink-0 border-b border-line bg-surface-raised px-6 py-2 text-xs text-violet-200">当前操作结束后将打开快速提问的话题。</p>}
    <div className="flex min-h-0 min-w-0 flex-1 overflow-hidden">
    {area === "workshop" && <StardustRail area={area} view={view} locked={navigationLocked} onNavigate={navigate} />}
    <div data-stardust-workspace={view} className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {view === "home" && <main className="relative flex min-h-0 flex-1 flex-col items-center justify-center overflow-y-auto bg-[radial-gradient(ellipse_at_top,rgba(124,58,237,0.08),transparent_55%)] p-6 sm:p-10"><div className="mb-8 text-center"><span className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-raised px-3 py-1 text-[11px] font-medium text-ink-muted"><StardustIcon glyph="✦" className="h-3 w-3 text-violet-400" /><span>Stardust Workbench</span></span><h2 className="mt-3 font-sans text-2xl font-semibold tracking-tight text-ink">选择工作区域</h2><p className="mt-1.5 text-xs text-ink-subtle">在独立工具工作台与旅途篇章演绎之间自由切换</p></div><div className="grid w-full max-w-4xl gap-5 sm:grid-cols-2">{STARDUST_AREAS.map((item) => <button key={item.id} type="button" data-stardust-area-card={item.id} data-stardust-navigation={item.id} onClick={() => navigate(item.id)} className="group relative flex min-h-56 cursor-pointer flex-col justify-between overflow-hidden rounded-2xl border border-line bg-surface-raised/85 p-7 text-left transition duration-200 ease-standard hover:border-line-strong hover:bg-[#1b1b22]"><div className="space-y-4"><div className="flex h-11 w-11 items-center justify-center rounded-xl border border-line bg-white/[0.03] text-violet-300 transition duration-200 group-hover:border-line-strong group-hover:bg-accent-soft group-hover:text-white"><StardustIcon glyph={item.icon} className="h-5 w-5" /></div><div><h4 className="font-sans text-lg font-semibold tracking-tight text-ink group-hover:text-white">{item.name}</h4><p className="mt-2 text-xs leading-6 text-ink-muted">{item.description}</p></div></div><p className="mt-6 flex items-center gap-1.5 text-xs font-medium text-violet-300 group-hover:text-violet-200"><span>进入{item.name}</span><span className="transition-transform duration-150 group-hover:translate-x-0.5">→</span></p></button>)}</div></main>}
      {findStardustArea(view) && <main className="min-h-0 flex-1 overflow-y-auto p-6 sm:p-8"><div className="mx-auto mb-6 max-w-5xl"><h2 className="font-sans text-lg font-semibold tracking-tight text-ink">{title}</h2><p className="mt-1 text-xs text-ink-subtle">{subtitle}</p></div><div data-stardust-area-grid={view} className="mx-auto grid w-full max-w-5xl gap-4 sm:grid-cols-2 lg:grid-cols-3">{STARDUST_MODULES.filter((module) => module.area === view).map((module) => <button key={module.id} type="button" data-stardust-tool-card={module.id} data-stardust-navigation={module.id} onClick={() => navigate(module.id)} className="group relative flex min-h-36 cursor-pointer flex-col justify-between overflow-hidden rounded-xl border border-line bg-surface-raised/75 p-5 text-left transition duration-150 ease-standard hover:border-line-strong hover:bg-[#1b1b22]"><div className="flex items-start justify-between gap-3"><div className="flex h-9 w-9 items-center justify-center rounded-lg border border-line bg-white/[0.03] text-violet-300 transition duration-150 group-hover:border-line-strong group-hover:bg-accent-soft group-hover:text-white"><StardustIcon glyph={module.icon} className="h-[18px] w-[18px]" /></div><span className="text-xs text-ink-subtle opacity-0 transition duration-150 group-hover:translate-x-0.5 group-hover:opacity-100">→</span></div><div className="mt-4"><h4 className="font-sans text-sm font-semibold text-ink group-hover:text-white">{module.name}</h4><p className="mt-1.5 text-xs leading-5 text-ink-muted">{module.description}</p></div></button>)}</div></main>}
      {STARDUST_VIEWS.map(({ key, Component }) => {
        const shown = activeModule?.view.key === key;
        if (!shown && !(keptAliveViews.has(key) && visited.has(key))) return null;
        return <div key={key} data-stardust-module-view={key} hidden={!shown} className="min-h-0 flex-1 overflow-hidden">
          <Suspense fallback={<p role="status" className="p-6 text-xs text-ink-muted">正在载入…</p>}>
            <Component moduleId={viewModules[key] ?? firstModuleOfView(key)} onBusyChange={busyHandlers[key]} />
          </Suspense>
        </div>;
      })}
    </div>
    </div>
  </div>;
}
