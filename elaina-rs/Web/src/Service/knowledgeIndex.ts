import type { ObjectEventEnvelope } from "./objectEvents";

/** The semantic index of knowledge chunks (`stardust_knowledge_index`). */
type KnowledgeIndexState = "idle" | "loading" | "indexing" | "unavailable";
interface KnowledgeProgress { knowledgeId: string; revision: number; chunks: number; embedded: number }
export interface KnowledgeIndexStatus { embedder: string; state: KnowledgeIndexState; error: string | null; knowledge: KnowledgeProgress[] }

const record = (value: unknown): value is Record<string, unknown> => !!value && typeof value === "object" && !Array.isArray(value);
const count = (value: unknown): value is number => Number.isSafeInteger(value) && Number(value) >= 0;
const states: readonly string[] = ["idle", "loading", "indexing", "unavailable"];

export function parseKnowledgeIndexStatus(value: unknown): KnowledgeIndexStatus | null {
  if (!record(value) || typeof value.embedder !== "string" || !states.includes(value.state as string)
    || !(value.error === null || typeof value.error === "string") || !Array.isArray(value.knowledge)) return null;
  const knowledge: KnowledgeProgress[] = [];
  for (const row of value.knowledge) {
    if (!record(row) || typeof row.knowledgeId !== "string" || !count(row.revision) || !count(row.chunks) || !count(row.embedded)) return null;
    knowledge.push({ knowledgeId: row.knowledgeId, revision: row.revision, chunks: row.chunks, embedded: row.embedded });
  }
  return { embedder: value.embedder, state: value.state as KnowledgeIndexState, error: value.error as string | null, knowledge };
}

export function parseKnowledgeIndexEvent(envelope: ObjectEventEnvelope): KnowledgeIndexStatus | null {
  const value = envelope.payload;
  if (envelope.source !== "service.stardust.resources" || !record(value) || value.owner !== "stardust"
    || value.workspace !== "resources" || value.event !== "knowledge_index") return null;
  return parseKnowledgeIndexStatus(value.status);
}

export type KnowledgeIndexTone = "done" | "busy" | "failed" | "empty";

/** What the knowledge view says about one base's semantic index. */
export function knowledgeIndexView(status: KnowledgeIndexStatus, knowledgeId: string): { tone: KnowledgeIndexTone; text: string; share: number | null } {
  const progress = status.knowledge.find((row) => row.knowledgeId === knowledgeId);
  if (status.state === "unavailable") {
    return { tone: "failed", text: `语义索引暂不可用：${status.error ?? "原因未知"}。检索暂时只用关键词。`, share: null };
  }
  if (!progress || progress.chunks === 0) return { tone: "empty", text: "没有可建立语义索引的文本。", share: null };
  const share = progress.embedded / progress.chunks;
  if (progress.embedded >= progress.chunks) {
    return { tone: "done", text: `语义索引已完成（${progress.chunks} 段），检索同时使用关键词和语义。`, share: 1 };
  }
  if (status.state === "loading") {
    return { tone: "busy", text: `正在加载语义模型…已索引 ${progress.embedded}/${progress.chunks} 段。`, share };
  }
  return { tone: "busy", text: `正在建立语义索引：${progress.embedded}/${progress.chunks} 段；完成前检索结合已建好的部分。`, share };
}
