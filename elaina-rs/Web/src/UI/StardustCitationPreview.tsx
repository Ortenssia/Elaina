import { createContext, useEffect, useState } from "react";
import { commandBus } from "../Service/commandBus";
import { citedLines, type CitedLine } from "../Service/stardustCitations";
import type { StardustResourceExcerpt } from "../Service/stardustResourceTypes";
import { Button } from "./ui/button";

/** Opens a cited excerpt in the chat's right panel; absent outside the chat view. */
export const StardustCitationContext = createContext<((excerpt: StardustResourceExcerpt) => void) | null>(null);

/** A cited excerpt in its surrounding lines of the pinned revision. */
export default function StardustCitationPreview({ excerpt, onClose }: { excerpt: StardustResourceExcerpt; onClose: () => void }) {
  const [lines, setLines] = useState<CitedLine[] | null>(null);
  const [state, setState] = useState<"reading" | "ready" | "excerpt">("reading");
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let alive = true;
    setLines(null); setState("reading"); setProblem("");
    commandBus.getStardustResourceContent(excerpt.source.id, excerpt.source.revision)
      .then((content) => {
        if (!alive) return;
        const found = citedLines(content, excerpt);
        setLines(found); setState(found ? "ready" : "excerpt");
      })
      .catch((error) => { if (alive) { setProblem(String(error)); setState("excerpt"); } });
    return () => { alive = false; };
  }, [excerpt]);
  const lineRange = excerpt.lineStart === null ? "" : excerpt.lineEnd !== null && excerpt.lineEnd !== excerpt.lineStart
    ? `行 ${excerpt.lineStart}–${excerpt.lineEnd}` : `行 ${excerpt.lineStart}`;
  return <section data-stardust-citation-preview={excerpt.citationId} aria-label="引用来源" className="space-y-3 rounded-xl border border-violet-300/20 bg-violet-950/20 p-3.5">
    <div className="flex items-start justify-between gap-3">
      <div className="min-w-0">
        <p className="break-words text-xs font-medium text-violet-100">{excerpt.displayName}</p>
        <p className="mt-1 flex flex-wrap gap-x-2 text-[10px] text-zinc-400">
          <span>v{excerpt.source.revision}</span>{excerpt.page !== null && <span>第 {excerpt.page} 页</span>}{lineRange && <span>{lineRange}</span>}
          {excerpt.collectionId && <span>知识库 {excerpt.collectionId} · v{excerpt.collectionRevision}</span>}
        </p>
      </div>
      <Button size="sm" variant="ghost" onClick={onClose}>关闭</Button>
    </div>
    {state === "reading" && <p className="text-[11px] text-zinc-500">正在读取原文…</p>}
    {state === "ready" && lines && <pre className="max-h-96 overflow-auto whitespace-pre-wrap break-words font-sans text-xs leading-6">{lines.map((line) =>
      <div key={line.number} data-cited-line={line.cited ? "" : undefined} className={line.cited ? "rounded bg-violet-400/15 text-zinc-100" : "text-zinc-500"}>
        <span className="mr-2 inline-block w-8 select-none text-right text-[10px] text-zinc-600">{line.number}</span>{line.text}
      </div>)}</pre>}
    {state === "excerpt" && <>
      <p className="text-[11px] text-zinc-500">{problem ? `原文暂时无法读取（${problem}），以下是引用片段。` : "找不到片段在原文中的位置，以下是引用片段。"}</p>
      <p data-stardust-citation-excerpt className="whitespace-pre-wrap break-words text-xs leading-6 text-zinc-200">{excerpt.text}</p>
    </>}
  </section>;
}
