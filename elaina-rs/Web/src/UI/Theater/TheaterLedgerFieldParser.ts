export type LedgerFieldPillTone = "info" | "warn" | "rose" | "ok" | "neutral";

export interface LedgerFieldDisplayItem {
  tag?: string;
  tone?: LedgerFieldPillTone;
  text: string;
}

const LEDGER_OK_TAGS = new Set([
  "已承认",
  "已完成",
  "已兑现",
  "已确认",
  "已获得",
  "已达成",
  "已解决",
  "已解锁",
]);

const LEDGER_INFO_TAGS = new Set([
  "已知",
  "情报",
  "线索",
  "穿着",
  "衣着",
  "外貌",
  "发型",
  "配饰",
  "身体",
  "情绪",
  "位置",
  "所在",
  "状态",
  "态度",
  "目标",
  "关系",
  "氛围",
  "天气",
  "时间",
]);

const LEDGER_WARN_TAGS = new Set([
  "未兑现",
  "待办",
  "约定",
  "期限",
  "怀疑",
  "动摇",
  "警戒",
  "注意",
  "待确认",
  "未完成",
]);

const LEDGER_ROSE_TAGS = new Set([
  "未揭穿",
  "未明",
  "秘密",
  "风险",
  "隐瞒",
  "隐患",
  "弱点",
  "危机",
  "伤势",
  "禁忌",
]);

const INLINE_KNOWN_PREFIX_SPLIT_RE =
  /\s+(?=(?:已知|未兑现|未揭穿|未明|已承认|待办|秘密|风险|穿着|衣着|外貌|发型|身体|情绪|位置|状态|态度|目标)[:：])/;

function splitClausesRespectingBrackets(line: string): string[] {
  const result: string[] = [];
  let buf = "";
  let depth = 0;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (ch === "(" || ch === "（" || ch === "【" || ch === "[") {
      depth += 1;
      buf += ch;
      continue;
    }
    if (ch === ")" || ch === "）" || ch === "】" || ch === "]") {
      if (depth > 0) depth -= 1;
      buf += ch;
      continue;
    }
    if ((ch === "；" || ch === ";") && depth === 0) {
      const trimmed = buf.trim();
      if (trimmed) result.push(trimmed);
      buf = "";
      continue;
    }
    buf += ch;
  }
  const tail = buf.trim();
  if (tail) result.push(tail);
  return result;
}

function classifyLedgerPrefixTone(tag: string): LedgerFieldPillTone {
  if (LEDGER_OK_TAGS.has(tag)) return "ok";
  if (LEDGER_WARN_TAGS.has(tag)) return "warn";
  if (LEDGER_ROSE_TAGS.has(tag)) return "rose";
  if (LEDGER_INFO_TAGS.has(tag)) return "info";
  return "neutral";
}

/**
 * Pure display formatter that splits dense semicolon/newline-joined memory ledger cell values
 * into structured clauses with optional semantic prefix tags (without mutating underlying data).
 */
export function parseLedgerFieldDisplayItems(rawValue: string): LedgerFieldDisplayItem[] {
  const normalized = String(rawValue ?? "").trim();
  if (!normalized) return [];

  const rawLines = normalized
    .split(/\r?\n+/)
    .map((line) => line.trim().replace(/^[-•·*]\s*/, ""))
    .filter(Boolean);

  const clauses: string[] = [];
  for (const line of rawLines) {
    const semiParts = splitClausesRespectingBrackets(line);
    for (const part of semiParts) {
      const subParts = part
        .split(INLINE_KNOWN_PREFIX_SPLIT_RE)
        .map((s) => s.trim())
        .filter(Boolean);
      clauses.push(...subParts);
    }
  }

  return clauses.map((clause) => {
    const prefixMatch = /^([^\s：:，,。；;、()（）【】\[\]]{1,8})[:：]\s*(.+)$/.exec(clause);
    if (prefixMatch) {
      const candidateTag = prefixMatch[1].trim();
      const body = prefixMatch[2].trim();
      const isKnownTag =
        LEDGER_OK_TAGS.has(candidateTag) ||
        LEDGER_INFO_TAGS.has(candidateTag) ||
        LEDGER_WARN_TAGS.has(candidateTag) ||
        LEDGER_ROSE_TAGS.has(candidateTag);
      if (
        body &&
        !/^https?$/i.test(candidateTag) &&
        (isKnownTag || candidateTag.length <= 6)
      ) {
        return {
          tag: candidateTag,
          tone: classifyLedgerPrefixTone(candidateTag),
          text: body,
        };
      }
    }
    return { text: clause };
  });
}
