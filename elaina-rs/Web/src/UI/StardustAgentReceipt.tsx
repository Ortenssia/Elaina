import type { StardustAgentToolRecord } from "../Service/stardustAgentTypes";

const labels = { proposed: "已提出", running: "正在执行", succeeded: "已完成", failed: "失败", needs_input: "需要补充输入", pending_approval: "等待授权", unknown_outcome: "结果未确认", not_executed: "未执行" };
export const stardustAgentToolName = (id: string, fallback?: string) => ({
  "capability.stardust_time": "读取当前时间", "capability.stardust_list_sources": "列出工作台资料", "capability.stardust_read_source": "读取资料文本",
  "capability.stardust_search_knowledge": "检索知识库", "capability.stardust_read_webpage": "读取公开网页", "capability.stardust_web_search": "搜索网页",
}[id.startsWith("capability.") ? id : `capability.${id}`] ?? fallback ?? "工具");
const textKeys = ["text", "content", "answer", "snippet", "summary", "time", "now", "utc", "timestamp", "currentTime", "message", "error"];
const rowsKeys = ["result", "search", "payload", "output", "error", "sources", "resources", "items", "results", "excerpts", "pages", "data"];

/** Display source content and useful metadata, not internal model transcripts. */
function Result({ value, depth = 0 }: { value: unknown; depth?: number }) {
  if (depth > 5) return null;
  if (typeof value === "string") return <p className="whitespace-pre-wrap break-words text-xs leading-6 text-zinc-400">{value}</p>;
  if (Array.isArray(value)) return <div className="space-y-3">{value.slice(0, 128).map((row, index) => <Result key={index} value={row} depth={depth + 1} />)}</div>;
  if (!value || typeof value !== "object" || depth > 5) return null;
  const record = value as Record<string, unknown>;
  const title = typeof record.title === "string" ? record.title : typeof record.displayName === "string" ? record.displayName : typeof record.name === "string" ? record.name : undefined;
  const url = typeof record.url === "string" && /^https?:\/\//i.test(record.url) ? record.url : undefined;
  const text = typeof record.text === "string" && record.text ? [record.text] : textKeys.flatMap((key) => typeof record[key] === "string" && record[key] ? [record[key] as string] : []);
  const rows = rowsKeys.flatMap((key) => record[key] && typeof record[key] === "object" ? [record[key]] : []);
  if (!title && !url && !text.length && !rows.length) return <p className="text-xs text-zinc-500">工具返回了结构化结果，已保存到此任务。</p>;
  const source = record.source && typeof record.source === "object" ? record.source as Record<string, unknown> : undefined;
  const revision = typeof record.revision === "number" ? record.revision : source?.revision;
  const lineStart = record.startLine ?? record.lineStart, lineEnd = record.endLine ?? record.lineEnd;
  return <div className="space-y-2 rounded-lg border border-white/5 bg-black/10 p-3">
    {title && <p className="text-xs font-medium text-zinc-200">{title}</p>}
    {url && <a href={url} target="_blank" rel="noreferrer noopener" className="block break-all text-xs text-sky-300">{url}</a>}
    {typeof revision === "number" && <p className="text-[10px] text-zinc-500">资料版本 v{revision}{typeof lineStart === "number" && typeof lineEnd === "number" ? ` · 第 ${lineStart}–${lineEnd} 行` : ""}</p>}
    {record.retrievalMode === "keyword" && <p className="text-[10px] text-zinc-500">本地关键词检索</p>}
    {record.truncated === true && <p className="text-[10px] text-zinc-500">显示本次读取的部分内容。</p>}
    {text.map((part, index) => <Result key={index} value={part} depth={depth + 1} />)}
    {rows.map((row, index) => <Result key={index} value={row} depth={depth + 1} />)}
  </div>;
}
export default function StardustAgentReceipt({ record, name }: { record: StardustAgentToolRecord; name?: string }) {
  let output: unknown = record.output;
  try { output = JSON.parse(record.output); } catch { /* Plain executor text is also source data. */ }
  return <div data-agent-tool-record={record.callId} data-agent-tool-status={record.status} className="rounded-xl border border-white/10 bg-black/30 p-3.5 shadow-inner backdrop-blur-sm">
    <div className="mb-2.5 flex flex-wrap items-center justify-between gap-3 border-b border-white/5 pb-2">
      <span className="text-xs font-semibold text-zinc-200">{record.sequence}. {stardustAgentToolName(record.tool, name)}</span>
      <span className={`inline-block rounded-md px-2 py-0.5 text-[10px] font-medium border ${record.status === "failed" ? "border-rose-400/30 bg-rose-500/10 text-rose-300" : record.status === "unknown_outcome" ? "border-amber-400/30 bg-amber-500/10 text-amber-200" : "border-purple-400/30 bg-purple-500/10 text-purple-200"}`}>{labels[record.status]}</span>
    </div>
    {record.output && <Result value={output} />}
    {record.status === "unknown_outcome" && <p className="mt-2.5 rounded-lg border border-amber-500/30 bg-amber-950/20 p-2 text-xs leading-6 text-amber-200">未能确认这次调用的结果。记录会保留，不会自动重放工具。</p>}
    {record.status === "pending_approval" && <p className="mt-2 text-xs leading-6 text-zinc-400">此记录没有可操作的授权票据，请检查工具返回的说明。</p>}
  </div>;
}
