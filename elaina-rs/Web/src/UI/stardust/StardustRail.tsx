import { cn } from "../ui/cn";
import { StardustIcon } from "../ui/stardust-icons";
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
    <TooltipProvider delayDuration={200}>
      <nav aria-label={`${place.name}工具`} data-stardust-rail={area} className="flex w-13 shrink-0 flex-col items-center gap-1 overflow-y-auto border-r border-line bg-[#111115] py-2.5">
        {items.map((item, index) => {
          const active = view === item.id;
          return (
            <div key={item.id} className="contents">
              {index === 2 && <div aria-hidden="true" className="my-1.5 h-px w-6 bg-line" />}
              <Tooltip content={item.name}>
                <button
                  type="button"
                  data-stardust-navigation={item.id}
                  aria-label={item.name}
                  aria-current={active ? "page" : undefined}
                  disabled={locked}
                  onClick={() => onNavigate(item.id)}
                  className={cn(
                    "relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-lg border transition duration-150 ease-standard focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/45 disabled:cursor-not-allowed disabled:opacity-35",
                    active
                      ? "border-line-strong bg-accent-soft text-white"
                      : "border-transparent text-ink-subtle hover:bg-white/[0.06] hover:text-ink",
                  )}
                >
                  {active && <span aria-hidden="true" className=" absolute -left-2 h-4 w-0.5 rounded-r-full bg-violet-400" />}
                  <StardustIcon glyph={item.icon} className="h-[17px] w-[17px]" />
                </button>
              </Tooltip>
            </div>
          );
        })}
      </nav>
    </TooltipProvider>
  );
}
