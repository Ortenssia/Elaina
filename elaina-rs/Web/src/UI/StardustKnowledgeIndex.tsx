import { useKnowledgeIndex } from "../Service/useKnowledgeIndex";
import { knowledgeIndexView } from "../Service/knowledgeIndex";
import { Button } from "./ui/button";

const tones = {
  done: "border-emerald-400/20 bg-emerald-950/20 text-emerald-200",
  busy: "border-violet-400/20 bg-violet-950/20 text-violet-200",
  failed: "border-amber-500/30 bg-amber-950/20 text-amber-200",
  empty: "border-white/10 bg-black/20 text-zinc-400",
} as const;

/** The selected knowledge base's semantic index: progress, failure and retry. */
export default function StardustKnowledgeIndex({ knowledgeId }: { knowledgeId: string }) {
  const index = useKnowledgeIndex();
  if (!index.status) return index.error ? <p role="alert" className="text-xs text-rose-300">{index.error}</p> : null;
  const view = knowledgeIndexView(index.status, knowledgeId);
  return <div data-stardust-knowledge-index={view.tone} className={`space-y-2 rounded-xl border p-3 text-xs leading-5 ${tones[view.tone]}`}>
    <div className="flex flex-wrap items-center justify-between gap-3">
      <span>{view.text}</span>
      {view.tone === "failed" && <Button size="sm" disabled={index.retrying} onClick={() => void index.retry()}>{index.retrying ? "正在重试…" : "重试"}</Button>}
    </div>
    {view.tone === "busy" && view.share !== null && <div className="h-1.5 overflow-hidden rounded-full bg-white/10" role="progressbar" aria-label="语义索引进度"
      aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(view.share * 100)}>
      <div className="h-full rounded-full bg-violet-400/70 transition-all" style={{ width: `${Math.round(view.share * 100)}%` }} />
    </div>}
    {index.error && <p role="alert" className="text-rose-300">{index.error}</p>}
  </div>;
}
