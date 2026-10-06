import { cn } from "../ui/cn";
import { Tooltip, TooltipProvider } from "../ui/tooltip";
import { STARDUST_MODULES, findStardustArea, type StardustAreaId } from "./moduleRegistry";

interface Props {
  area: StardustAreaId;
  /** The current view: the area itself or one of its modules. */
  view: string;
  locked: boolean;
  onNavigate: (view: string) => void;
}

/** Narrow tool rail for an area: Stardust home, the area overview and its modules, all from the registry. */
export default function StardustRail({ area, view, locked, onNavigate }: Props) {
  const place = findStardustArea(area)!;
  const items = [
    { id: "home", icon: "⌂", name: "Stardust 首页" },
    { id: place.id, icon: place.icon, name: `${place.name}总览` },
    ...STARDUST_MODULES.filter((module) => module.area === area).map((module) => ({ id: module.id, icon: module.icon, name: module.name })),
  ];
  return (
    <TooltipProvider delayDuration={250}>
      <nav aria-label={`${place.name}工具`} data-stardust-rail={area} className="flex w-14 shrink-0 flex-col items-center gap-1.5 overflow-y-auto border-r border-line bg-gradient-to-b from-surface-raised/95 to-surface/95 py-3">
        {items.map((item, index) => (
          <div key={item.id} className="contents">
            {index === 2 && <div aria-hidden="true" className="my-1 h-px w-7 bg-line" />}
            <Tooltip content={item.name}>
              <button
                type="button"
                data-stardust-navigation={item.id}
                aria-label={item.name}
                aria-current={view === item.id ? "page" : undefined}
                disabled={locked}
                onClick={() => onNavigate(item.id)}
                className={cn(
                  "flex h-10 w-10 items-center justify-center rounded-control border text-base transition duration-150 ease-standard focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/50 disabled:cursor-not-allowed disabled:opacity-35",
                  view === item.id
                    ? "border-accent/45 bg-accent-soft text-white shadow-glow"
                    : "border-transparent text-ink-muted hover:border-line hover:bg-white/[0.06] hover:text-gold",
                )}
              >
                <span aria-hidden="true">{item.icon}</span>
              </button>
            </Tooltip>
          </div>
        ))}
      </nav>
    </TooltipProvider>
  );
}
