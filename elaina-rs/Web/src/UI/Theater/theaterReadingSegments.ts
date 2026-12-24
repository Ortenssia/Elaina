import {
  splitTavernProseAndHtmlSegments,
  type TavernCompatPreparedPage,
} from "./renderers/tavernCompatPipeline";
import {
  extractTheaterThinkingBlocks,
  stripRawVariableUpdateBlocks,
} from "./theaterRichText";

export type TheaterReadingScope = "all" | "dialogue";

export interface TheaterReadingSegment {
  id: string;
  paragraphIndex: number;
  kind: "dialogue" | "narration";
  text: string;
}

const MIN_CHUNK_CHARS = 10;
const MAX_CHUNK_CHARS = 80;
const MERGE_MAX_CHARS = 86;

/**
 * Checks whether a cleaned text fragment contains at least one speakable character
 * (CJK ideograph, Hiragana/Katakana, Latin letter, or Arabic digit).
 */
function hasSpeakableChars(text: string): boolean {
  return /[\u4E00-\u9FFF\u3400-\u4DBFA-Za-z0-9\u3040-\u30FF\uAC00-\uD7AF]/.test(text);
}

/**
 * Strips thinking blocks, MVU variable blocks, HTML tags/details, Markdown syntax,
 * image embeds, and decorative dividers while preserving natural punctuation and quotes.
 */
export function cleanTextForSpeech(raw: string): string {
  if (!raw) return "";
  const { prose } = extractTheaterThinkingBlocks(raw);
  let text = stripRawVariableUpdateBlocks(prose);

  // Strip HTML comments, <style>, <script>, <details> blocks, and any remaining HTML tags
  text = text
    .replace(/<!--[\s\S]*?-->/g, " ")
    .replace(/<(style|script|details)\b[^>]*>[\s\S]*?<\/\1>/gi, " ")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/?(?:p|div|li|blockquote|h[1-6]|tr)\b[^>]*>/gi, "\n")
    .replace(/<[^>]+>/g, "");

  // Remove Markdown images `![alt](url)` completely; unwrap `[label](url)` -> `label`
  text = text
    .replace(/!\[[^\]]*\]\([^)]+\)/g, " ")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1");

  // Remove fenced code blocks (often card HTML/JSON remnants)
  text = text.replace(/```[\s\S]*?```/g, " ");

  // Strip inline Markdown emphasis / code / headings / blockquotes
  text = text
    .replace(/^\s{0,3}(?:#{1,6}|>+)\s+/gm, "")
    .replace(/(\*\*|__|~~|`)/g, "")
    .replace(/(^|[\s\u4E00-\u9FFF，。！？、；：“”「」『』（）()])\*([^*\n]+)\*(?=$|[\s\u4E00-\u9FFF，。！？、；：“”「」『』（）()])/g, "$1$2");

  // Strip standalone decorative dividers & ornament glyphs
  text = text
    .replace(/^[ \t]*(?:[-_*=—━─·•✦❖◈◆◇★☆]{3,})[ \t]*$/gm, " ")
    .replace(/[✦❖◈◆◇★☆•▪▫◦]/g, " ");

  // Normalize whitespace & collapse empty lines
  text = text
    .replace(/\r\n?/g, "\n")
    .replace(/[ \t]+/g, " ")
    .replace(/\n+/g, " ")
    .trim();

  return text;
}

interface RawSpan {
  kind: "dialogue" | "narration";
  text: string;
}

/**
 * Splits a single cleaned paragraph into ordered narration and dialogue spans
 * using Chinese & Western quote delimiters (`“...”`, `「...」`, `『...』`, `"..."`).
 */
function splitParagraphIntoSpans(cleanParagraph: string): RawSpan[] {
  const spans: RawSpan[] = [];
  const quoteRe = /“([^”]+)”|「([^」]+)」|『([^』]+)』|"([^"\n]+)"/g;
  let lastIdx = 0;
  let match: RegExpExecArray | null;

  while ((match = quoteRe.exec(cleanParagraph)) !== null) {
    const before = cleanParagraph.slice(lastIdx, match.index).trim();
    if (before && hasSpeakableChars(before)) {
      spans.push({ kind: "narration", text: before });
    }
    const inner = (match[1] ?? match[2] ?? match[3] ?? match[4] ?? "").trim();
    if (inner && hasSpeakableChars(inner)) {
      spans.push({ kind: "dialogue", text: inner });
    }
    lastIdx = match.index + match[0].length;
  }

  const tail = cleanParagraph.slice(lastIdx).trim();
  if (tail && hasSpeakableChars(tail)) {
    spans.push({ kind: "narration", text: tail });
  }

  return spans;
}

/**
 * Hard-splits an extra-long clause (> MAX_CHUNK_CHARS) without mid-word breaks when possible.
 */
function hardSplitChunk(text: string): string[] {
  const out: string[] = [];
  let rest = text.trim();
  while (rest.length > MAX_CHUNK_CHARS) {
    let cut = MAX_CHUNK_CHARS;
    // Prefer splitting at a space if near the boundary for English/mixed spans
    const spaceIdx = rest.lastIndexOf(" ", MAX_CHUNK_CHARS);
    if (spaceIdx >= 36) {
      cut = spaceIdx;
    }
    const head = rest.slice(0, cut).trim();
    if (head) out.push(head);
    rest = rest.slice(cut).trim();
  }
  if (rest) out.push(rest);
  return out;
}

/**
 * Splits a long sentence (> MAX_CHUNK_CHARS) at secondary clause boundaries (`，；,;——、`).
 */
function splitLongSentence(sentence: string): string[] {
  if (sentence.length <= MAX_CHUNK_CHARS) return [sentence];
  const clauseParts = sentence
    .split(/(?<=[，；,;、]|——)/)
    .map((s) => s.trim())
    .filter(Boolean);

  const grouped: string[] = [];
  let buf = "";
  for (const part of clauseParts) {
    if (!buf) {
      if (part.length > MAX_CHUNK_CHARS) {
        grouped.push(...hardSplitChunk(part));
      } else {
        buf = part;
      }
      continue;
    }
    if (buf.length + part.length <= MAX_CHUNK_CHARS) {
      buf += part;
    } else {
      grouped.push(buf);
      if (part.length > MAX_CHUNK_CHARS) {
        grouped.push(...hardSplitChunk(part));
        buf = "";
      } else {
        buf = part;
      }
    }
  }
  if (buf) grouped.push(buf);
  return grouped;
}

/**
 * Chunks a span into natural 15–80 character sentences suitable for low-latency TTS
 * with smooth lookahead prefetching, merging tiny (< 10 char) fragments with neighbors.
 */
function chunkSpanIntoSentences(text: string): string[] {
  const primaryParts = text
    .split(/(?<=[。！？!?…]|\.{3})/)
    .map((s) => s.trim())
    .filter((s) => s.length > 0 && hasSpeakableChars(s));

  const expanded: string[] = [];
  for (const part of primaryParts) {
    expanded.push(...splitLongSentence(part));
  }
  if (expanded.length <= 1) return expanded;

  // Merge tiny fragments (< MIN_CHUNK_CHARS) with adjacent chunks while staying under MERGE_MAX_CHARS
  const merged: string[] = [];
  for (let i = 0; i < expanded.length; i++) {
    const cur = expanded[i];
    if (cur.length < MIN_CHUNK_CHARS) {
      if (merged.length > 0 && merged[merged.length - 1].length + cur.length <= MERGE_MAX_CHARS) {
        merged[merged.length - 1] += cur;
        continue;
      }
      if (i + 1 < expanded.length && cur.length + expanded[i + 1].length <= MERGE_MAX_CHARS) {
        expanded[i + 1] = cur + expanded[i + 1];
        continue;
      }
    }
    merged.push(cur);
  }

  return merged;
}

/**
 * Pure extractor that converts rendered page paragraphs into ordered, speech-ready
 * dual-track (`narration` / `dialogue`) segments with exact `paragraphIndex` alignment.
 */
export function extractTheaterReadingSegments(params: {
  paragraphs: string[];
  scope: TheaterReadingScope;
}): TheaterReadingSegment[] {
  const { paragraphs, scope } = params;
  const result: TheaterReadingSegment[] = [];
  let seq = 0;

  for (let pIdx = 0; pIdx < paragraphs.length; pIdx++) {
    const cleaned = cleanTextForSpeech(paragraphs[pIdx] ?? "");
    if (!cleaned || !hasSpeakableChars(cleaned)) continue;

    const spans = splitParagraphIntoSpans(cleaned);
    for (const span of spans) {
      if (scope === "dialogue" && span.kind !== "dialogue") continue;
      const chunks = chunkSpanIntoSentences(span.text);
      for (const chunk of chunks) {
        if (!hasSpeakableChars(chunk)) continue;
        result.push({
          id: `seg_${pIdx}_${seq++}`,
          paragraphIndex: pIdx,
          kind: span.kind,
          text: chunk,
        });
      }
    }
  }

  return result;
}

/**
 * Extracts long user-selected prose into speech segments without any 240-char truncation.
 */
export function extractSelectionReadingSegments(rawText: string): TheaterReadingSegment[] {
  const paragraphs = (rawText ?? "")
    .replace(/\r\n?/g, "\n")
    .split(/\n+/)
    .map((p) => p.trim())
    .filter(Boolean);
  return extractTheaterReadingSegments({ paragraphs, scope: "all" }).map((seg) => ({
    ...seg,
    paragraphIndex: -1,
  }));
}

/**
 * Extracts plain prose paragraphs in exact 1-to-1 order with `<p data-reader-para={idx}>`
 * rendered by `TavernCompatRenderer`.
 */
export function extractPlainProseParagraphsFromPreparedPage(
  prepared: TavernCompatPreparedPage | null,
): string[] {
  if (!prepared) return [];
  const paragraphs: string[] = [];
  for (const block of prepared.blocks) {
    if (block.kind !== "prose") continue;
    const segments = splitTavernProseAndHtmlSegments(block.text);
    for (const seg of segments) {
      if (seg.kind === "prose") {
        paragraphs.push(seg.text);
      }
    }
  }
  return paragraphs;
}

/**
 * Extracts plain prose paragraphs in exact 1-to-1 order with `<p data-reader-para={idx}>`
 * rendered by `GrimoirePageRenderer`.
 */
export function extractPlainProseParagraphsFromGrimoireBeats(
  parsedRevealedBeats: Array<{
    extracted: {
      prose?: string;
      inlineFoldBlocks?: unknown[];
      inlineBannerBlocks?: unknown[];
      statusBlocks?: unknown[];
    };
  }>,
): string[] {
  const paragraphs: string[] = [];
  for (const { extracted } of parsedRevealedBeats) {
    const proseText = extracted.prose ?? "";
    const foldBlocks = extracted.inlineFoldBlocks ?? [];
    const bannerBlocks = extracted.inlineBannerBlocks ?? [];
    if (
      !proseText &&
      foldBlocks.length === 0 &&
      bannerBlocks.length === 0 &&
      (extracted.statusBlocks?.length ?? 0) > 0
    ) {
      continue;
    }
    if (
      proseText &&
      (foldBlocks.length > 0 || bannerBlocks.length > 0) &&
      proseText.includes("@@ELAINA_")
    ) {
      const markerRe = /@@ELAINA_(FOLD|BANNER)_BLOCK_(\d+)@@/g;
      let lastIdx = 0;
      let m: RegExpExecArray | null;
      while ((m = markerRe.exec(proseText)) !== null) {
        const chunk = proseText.slice(lastIdx, m.index).trim();
        if (chunk) paragraphs.push(chunk);
        lastIdx = m.index + m[0].length;
      }
      const tail = proseText.slice(lastIdx).trim();
      if (tail) paragraphs.push(tail);
    } else if (proseText) {
      paragraphs.push(proseText);
    }
  }
  return paragraphs;
}
