import { useEffect, useState } from "react";
import InteractiveSurface from "../../Renderer/InteractiveSurface";
import type { LoadingStep } from "../LoadingScreen";

/** Stage completion is measured; model loading itself has no percentage API. */
export default function BackgroundLoadingStatus({ steps }: { steps: LoadingStep[] }) {
  const pending = steps.find(step => step.status === "loading" || step.status === "pending");
  const failed = steps.find(step => step.status === "error");
  const done = steps.filter(step => step.status === "done").length;
  const complete = steps.length > 0 && done === steps.length;
  const [dismissed, setDismissed] = useState(false);
  useEffect(() => {
    if (!complete) { setDismissed(false); return; }
    const timer = window.setTimeout(() => setDismissed(true), 4000);
    return () => window.clearTimeout(timer);
  }, [complete]);
  if (dismissed || steps.length === 0) return null;
  return (
    <InteractiveSurface regionId="background_engine_loading" data-no-drag
      className="fixed top-4 left-4 z-[10002] w-80 max-w-[calc(100vw-2rem)] rounded-xl border border-violet-300/25 bg-slate-950/95 p-3 text-violet-100 shadow-lg">
      <div role="status" className="text-xs font-semibold">{complete ? "引擎已就绪 · 语音试合成通过" : failed && !pending ? "引擎准备未完成" : "引擎正在后台准备"}</div>
      <div className="mt-1 text-xs text-violet-200/80">{pending?.sublabel ?? failed?.sublabel ?? "现在可以使用语音。"}</div>
      <progress className="mt-2 h-1.5 w-full accent-violet-400" aria-label="启动阶段进度" value={done} max={steps.length} />
      {pending && <progress className="mt-1 h-1 w-full accent-violet-400" aria-label="当前阶段仍在加载" />}
      <div className="mt-1 text-[10px] text-violet-200/70">{done}/{steps.length} 个阶段完成{pending ? " · 模型加载进度尚不可测量" : ""}</div>
      {!pending && <button type="button" className="mt-2 text-xs underline" onClick={() => setDismissed(true)}>收起</button>}
    </InteractiveSurface>
  );
}
