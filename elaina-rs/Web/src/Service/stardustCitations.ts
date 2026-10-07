import type { StardustChatExchange } from "./stardustChatTypes";
import type { StardustResourceContent, StardustResourceExcerpt } from "./stardustResourceTypes";

/** Citations in answers: the model is told to cite excerpts by `citationId`. */
const SEARCH_TOOL = "capability.stardust_search_knowledge";
const record = (value: unknown): value is Record<string, unknown> => !!value && typeof value === "object" && !Array.isArray(value);
const isExcerpt = (value: unknown): value is StardustResourceExcerpt => record(value) && typeof value.citationId === "string"
  && record(value.source) && typeof value.source.id === "string" && Number.isSafeInteger(value.source.revision)
  && typeof value.displayName === "string" && typeof value.text === "string";

/** Excerpts a knowledge search tool call returned; malformed results give none. */
function toolExcerpts(result: string): StardustResourceExcerpt[] {
  try {
    const excerpts: unknown = JSON.parse(result)?.result?.search?.excerpts;
    return Array.isArray(excerpts) ? excerpts.filter(isExcerpt) : [];
  } catch { return []; }
}

/** Every excerpt a topic's answers may cite, by citation id: the inputs' snapshots, then knowledge search results. */
export function topicExcerpts(exchanges: StardustChatExchange[]): Map<string, StardustResourceExcerpt> {
  const known = new Map<string, StardustResourceExcerpt>();
  const add = (excerpt: StardustResourceExcerpt) => { if (!known.has(excerpt.citationId)) known.set(excerpt.citationId, excerpt); };
  for (const exchange of exchanges) {
    exchange.contextSnapshot?.excerpts?.forEach(add);
    for (const response of exchange.responses) {
      for (const call of response.toolCalls ?? []) if (call.name === SEARCH_TOOL && call.status === "completed") toolExcerpts(call.result).forEach(add);
    }
  }
  return known;
}

export type CitationPart = string | { ids: string[] };
const GROUP = /\[([^[\]\n]{1,800})\]/g;
/** The ids of a bracketed group, or null unless every part is a known id. `citationId:` prefixes are allowed. */
function groupIds(inner: string, known: ReadonlyMap<string, unknown>): string[] | null {
  const ids = inner.split(/[\s,，、;；]+/).map((part) => part.replace(/^citation(?:id)?[:：]/i, "")).filter(Boolean);
  return ids.length && ids.every((id) => known.has(id)) ? ids : null;
}

/** Splits text at bracketed groups of known citation ids. */
export function splitCitations(text: string, known: ReadonlyMap<string, unknown>): CitationPart[] {
  const parts: CitationPart[] = [];
  let last = 0;
  for (const match of text.matchAll(GROUP)) {
    const ids = groupIds(match[1], known);
    if (!ids) continue;
    if (match.index > last) parts.push(text.slice(last, match.index));
    parts.push({ ids });
    last = match.index + match[0].length;
  }
  if (last < text.length) parts.push(text.slice(last));
  return parts;
}

/** Cited ids numbered by first appearance in `text`. */
export function citationNumbers(text: string, known: ReadonlyMap<string, unknown>): Map<string, number> {
  const numbers = new Map<string, number>();
  for (const part of splitCitations(text, known)) {
    if (typeof part !== "string") for (const id of part.ids) if (!numbers.has(id)) numbers.set(id, numbers.size + 1);
  }
  return numbers;
}

export interface CitedLine { number: number; text: string; cited: boolean }
/** The excerpt's lines in its page of the pinned revision, with `around` lines on each side; null when they cannot be found. */
export function citedLines(content: StardustResourceContent, excerpt: StardustResourceExcerpt, around = 3): CitedLine[] | null {
  const page = content.pages.find((candidate) => (candidate.page ?? null) === excerpt.page) ?? (content.pages.length === 1 ? content.pages[0] : undefined);
  if (!page || excerpt.lineStart === null) return null;
  const lines = page.text.split("\n");
  const start = excerpt.lineStart, end = excerpt.lineEnd ?? excerpt.lineStart;
  if (start < 1 || end < start || end > lines.length) return null;
  const from = Math.max(1, start - around), to = Math.min(lines.length, end + around);
  return lines.slice(from - 1, to).map((text, index) => ({ number: from + index, text, cited: from + index >= start && from + index <= end }));
}
