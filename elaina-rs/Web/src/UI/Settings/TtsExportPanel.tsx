import { useEffect, useState } from "react";
import { useTtsExport } from "../../Service/settings/ttsExport";
import type { TtsModelCatalogEntry } from "../../Service/tts";
import { settingsInput } from "./SettingsComponents";

export function TtsExportPanel({ catalog, selectedModel, onCatalogChange }: {
  catalog: Extract<TtsModelCatalogEntry, { type: "style-bert" }>;
  selectedModel: string;
  onCatalogChange?: (entries: TtsModelCatalogEntry[]) => void;
}) {
  const candidates = catalog.convertible_models ?? catalog.unavailable_models ?? [];
  const [model, setModel] = useState(candidates.includes(selectedModel) ? selectedModel : candidates[0] ?? "");
  const state = useTtsExport(onCatalogChange);
  const running = state.job?.status === "running";
  useEffect(() => {
    if (!candidates.includes(model)) setModel(candidates.includes(selectedModel) ? selectedModel : candidates[0] ?? "");
  }, [catalog, selectedModel, model]);
  return <section aria-label="权重转换" className="col-span-full rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3">
    <div className="flex items-center justify-between gap-2"><h4 className="text-xs font-bold text-[var(--elaina-gold)]">转换为 ONNX</h4>
      <button type="button" onClick={() => void state.refreshCatalog()} className="text-[10px] text-[var(--elaina-gold)]">刷新权重列表</button></div>
    <p className="my-2 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">将本地权重转换为当前语音后端可用的格式，保留原始文件与精度。转换使用 CPU，可能需要十多分钟；关闭设定书后会在后台继续，退出 Elaina 会停止。</p>
    {candidates.length > 0 ? <div className="flex flex-wrap gap-2">
      <label className="min-w-0 flex-1"><span className="sr-only">待转换权重</span>
        <select aria-label="待转换权重" className={settingsInput} value={model} disabled={running || state.busy} onChange={event => setModel(event.target.value)}>
          {candidates.map(id => <option key={id} value={id}>{id}</option>)}
        </select></label>
      <button type="button" disabled={!model || running || state.busy} onClick={() => void state.start(model)}
        className="rounded-lg border border-[var(--elaina-gold)]/35 bg-[var(--elaina-gold)]/10 px-3 py-2 text-xs text-[var(--elaina-gold)] disabled:opacity-40">开始转换</button>
    </div> : <p className="text-[10px] text-[var(--elaina-text-muted)]">当前没有待转换的本地权重。</p>}
    {state.job && <div className="mt-3 space-y-2 text-[11px]" aria-live="polite">
      <p className="break-all text-[var(--elaina-text-muted)]">{state.job.model}</p>
      <p className={state.job.status === "failed" ? "text-rose-300" : "text-[var(--elaina-text-main)]"}>{state.job.message}</p>
      {running && <><div role="progressbar" aria-label="权重转换进度" aria-valuetext={state.job.message} className="h-1 animate-pulse rounded bg-[var(--elaina-gold)]/40 motion-reduce:animate-none" />
        <button type="button" disabled={state.busy} onClick={() => void state.cancel()} className="text-[var(--elaina-gold)] disabled:opacity-40">取消转换</button></>}
      {state.job.status === "finished" && <p className="text-[var(--elaina-text-muted)]">可在上方选择新权重，再点击“启动并应用”。</p>}
      <details><summary className="cursor-pointer text-[var(--elaina-text-muted)]">转换日志</summary><pre className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap break-all text-[10px]">{state.job.log_tail || "日志正在更新…"}</pre></details>
    </div>}
    {state.error && <p role="alert" className="mt-2 text-[11px] text-rose-300">{state.error}</p>}
  </section>;
}
