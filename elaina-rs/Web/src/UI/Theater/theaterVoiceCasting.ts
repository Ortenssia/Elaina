/**
 * Conservative Multi-Speaker Voice Casting for 《妮可冒险谭》 Theater Reader.
 *
 * Design principles:
 * 1. Conservative explicit-name attribution only: requires explicit speaker brackets
 *    (`【店老板】：“……”`), colon script prefixes (`苏晚照：“……”`), or nearby speech
 *    verbs (`苏晚照轻声道：“……”`, `“……”林风说道`).
 * 2. Explicitly skips emphasis/scare quotes (short <=4-char terms preceded by
 *    `所谓`/`称为`/`叫做`/`名为` or surrounded by non-speech verbs) to avoid false casts.
 * 3. Deterministic FNV-1a hashing of named NPCs onto Kokoro's curated Chinese `zm_*` /
 *    `zf_*` pools (honoring explicit gender hints when present), so a named NPC always
 *    keeps a stable voice without random gender flips.
 * 4. Ambiguous dialogue safely falls back to the primary lead voice (card `voiceBinding`
 *    or IndexTTS-2.5 / default `dialogueVoice`).
 */

import type { TheaterVoiceBinding } from "../../Service/theaterApi";
import { cleanTextForSpeech, type TheaterReadingSegment } from "./theaterReadingSegments";

/** Curated Chinese female Kokoro voices for NPC casting (excluding default zf_001/zf_003 to stay distinct). */
export const CURATED_KOKORO_ZH_FEMALE_VOICES: readonly string[] = [
  "zf_002",
  "zf_004",
  "zf_005",
  "zf_006",
  "zf_007",
  "zf_008",
  "zf_017",
  "zf_018",
  "zf_019",
  "zf_021",
  "zf_022",
  "zf_023",
  "zf_024",
  "zf_026",
] as const;

/** Curated Chinese male Kokoro voices for NPC & male player casting. */
export const CURATED_KOKORO_ZH_MALE_VOICES: readonly string[] = [
  "zm_009",
  "zm_010",
  "zm_011",
  "zm_012",
  "zm_013",
  "zm_014",
  "zm_015",
  "zm_016",
  "zm_020",
  "zm_025",
  "zm_029",
  "zm_030",
  "zm_033",
  "zm_035",
] as const;

export type TheaterSpeakerGenderHint = "male" | "female" | "unknown";
export type SpeakerAttributionConfidence = "explicit" | "none";

export interface InferSpeakerInput {
  /** Dialogue text (may be the full quote or a sentence chunk inside a longer quote). */
  dialogueText: string;
  /** Full paragraph text (raw or cleaned) containing this dialogue span. */
  paragraphText: string;
  /** Optional previous paragraph text for cross-paragraph lead-in (`苏晚照道：\n「……」`). */
  prevParagraphText?: string;
  /** Optional 0-based occurrence index when identical dialogue appears multiple times in one paragraph. */
  occurrenceIndex?: number;
  /** Known character names (lead, player, guests, mapped speakers) prioritized during matching. */
  knownNames?: string[];
}

export interface InferredSpeakerResult {
  speaker: string | null;
  isEmphasisQuote: boolean;
  confidence: SpeakerAttributionConfidence;
  reason: string;
}

export interface ResolveSpeakerVoiceParams {
  segment: TheaterReadingSegment;
  paragraphText?: string;
  prevParagraphText?: string;
  explicitSpeaker?: string | null;
  charName?: string | null;
  charVoiceBinding?: TheaterVoiceBinding | null;
  userName?: string | null;
  speakerVoiceMap?: Record<string, string> | null;
  guestCardVoices?: Record<string, TheaterVoiceBinding | null> | null;
  narratorVoice: string;
  dialogueVoice: string;
  effectiveEngineMode: "dual" | "kokoro" | "indextts25";
  effectiveIndexRefAudioPath?: string;
  multiSpeakerEnabled?: boolean;
  availableKokoroVoices?: string[];
}

export type ResolvedVoiceTarget =
  | {
      action: "mute";
      speaker: string | null;
      role: "user" | "npc" | "lead" | "narrator";
      reason: string;
    }
  | {
      action: "speak";
      speaker: string | null;
      role: "narrator" | "lead" | "user" | "guest" | "npc" | "emphasis_quote";
      provider: string;
      model?: string;
      language: string;
      refAudioPath?: string;
      style?: string;
      useIndexEmotion: boolean;
      reason: string;
    };

// ── Pattern Tables ────────────────────────────────────────────────────────────

const NON_SPEAKER_LABELS = new Set([
  "旁白",
  "系统",
  "提示",
  "注意",
  "说明",
  "备注",
  "时间",
  "地点",
  "场景",
  "天气",
  "日期",
  "状态",
  "心情",
  "好感",
  "好感度",
  "物品",
  "任务",
  "装备",
  "属性",
  "背景",
  "事件",
  "章节",
  "总结",
  "narrator",
  "system",
  "note",
  "status",
  "scene",
  "time",
  "location",
]);

const PRONOUN_OR_STOPWORD_SUBJECTS = new Set([
  "他",
  "她",
  "它",
  "我",
  "你",
  "您",
  "咱",
  "俺",
  "自己",
  "众人",
  "大家",
  "有人",
  "某人",
  "那人",
  "这人",
  "对方",
  "两人",
  "二人",
  "三人",
  "他们",
  "她们",
  "我们",
  "你们",
  "谁",
  "声音",
  "语气",
  "话音",
  "低语",
  "笑声",
  "空气",
  "四周",
  "忽然",
  "突然",
  "随即",
  "随后",
  "紧接着",
  "接着",
  "然后",
  "片刻",
  "良久",
  "此时",
  "这时",
  "于是",
  "只是",
  "不过",
  "但是",
  "然而",
  "同时",
  "一边",
  "一面",
  "正要",
  "刚要",
  "连忙",
  "急忙",
  "不禁",
  "忍不住",
  "缓缓",
  "轻轻",
  "微微",
  "淡淡",
  "默默",
  "悄悄",
  "似乎",
  "仿佛",
  "好像",
  "只见",
  "闻言",
  "见状",
  "听罢",
  "说完",
  "话落",
  "轻声",
  "低声",
  "冷声",
  "沉声",
  "柔声",
  "温声",
  "朗声",
  "高声",
  "厉声",
  "哑声",
  "笑着",
  "微笑着",
  "冷笑着",
  "轻笑着",
  "叹了口气",
  "开口",
  "问道",
  "说道",
  "回答",
  "解释",
  "he",
  "she",
  "it",
  "i",
  "you",
  "we",
  "they",
  "someone",
  "somebody",
  "nobody",
  "everyone",
]);

const LEADING_DISCOURSE_PREFIX_RE =
  /^(?:而|但|但是|不过|然而|于是|随后|随即|接着|紧接着|这时|此时|片刻后|良久|闻言|见状|听罢|只见|忽然|突然|与此同时|另一边|一旁|一旁的|旁边的|身旁的|眼前的|对面的|那位|这位|那个|这个|那名|这名)\s*/;

const ZH_SPEECH_VERBS =
  "(?:轻声道|低声道|冷声道|沉声道|柔声道|温声道|朗声道|高声道|厉声道|哑声道|微笑道|冷笑道|苦笑道|轻笑道|大笑道|笑道|开口道|说道|问道|反问道|追问道|质问道|喝问道|答道|回答道|回道|叹道|叹息道|呢喃道|喃喃道|嘀咕道|嘟囔道|叮嘱道|嘱咐道|解释道|打趣道|调侃道|抱怨道|催促道|安慰道|劝道|哼道|嗤笑道|附和道|插嘴道|插话道|接话道|接道|感叹道|惊呼道|脱口道|怒道|喝道|喊道|叫道|唤道|提醒道|补充道|继续道|宣布道|宣告道|挑眉道|勾唇道|咬牙道|眯眼道|撇嘴道|顿了顿道|开口说|笑着说|轻声说|低声说|冷声说|开口问|轻声问|低声问|反问|追问|质问|喝问|回答|回应|解释|打趣|调侃|叮嘱|嘱咐|抱怨|催促|安慰|惊呼|感叹|附和|怒喝|低语|轻语|呢喃|喃喃|嘀咕|嘟囔|宣告|宣布|提醒|补充|插话|开口|说道|说|问|答|喊|叫|唤|叹|道)";

const EN_SPEECH_VERBS =
  "(?:said|asked|replied|whispered|murmured|shouted|exclaimed|answered|muttered|sighed|laughed|called|added|rejoined|continued)";

const PRE_QUOTE_SPEECH_TAIL_RE = new RegExp(
  `(?:${ZH_SPEECH_VERBS}|\\b${EN_SPEECH_VERBS}\\b)[\\s,，、:：—-]*$`,
  "i",
);

const POST_QUOTE_SPEECH_VERB_RE = new RegExp(
  `(?:${ZH_SPEECH_VERBS}|\\b${EN_SPEECH_VERBS}\\b)`,
  "i",
);

const ACTION_OR_ADVERB_BOUNDARY_RE =
  /(?:擦了擦|端起|拿起|放下|抬头|低头|转身|回头|皱了皱眉|皱起眉|皱眉|挑眉|眯眼|眯起眼|勾唇|撇嘴|摆摆手|摆手|摇摇头|摇头|点点头|点头|眨了眨眼|眨眼|叹了口气|叹气|轻叹|微笑着|微笑|冷笑着|冷笑|轻笑着|轻笑|苦笑着|苦笑|笑着|微微|轻轻|缓缓|淡淡|默默|悄悄|连忙|急忙|突然|忽然|不禁|冷冷|轻声|低声|冷声|沉声|柔声|温声|一边|一面|正要|刚要|伸手|抬手|抬眼|垂眸|敛眸|抿唇|轻抿|耸肩|摊手|慢悠悠|不动声色|意味深长).*$/;

const EMPHASIS_BEFORE_RE =
  /(?:所谓的?|称为|叫做|名为|号称|俗称|简称|统称|自称|称作|唤作|写着|刻着|标着|印着|题为|之称|这种|那种|这个|那个|一丝|一种|一点|一抹|一个|一位)\s*$/;

const NON_SPEECH_BEFORE_RE =
  /(?:露出|闪过|浮现|带着|透着|满是|充满|陷入|进入|处于|构成|代表|象征|意味着|算是|堪称|如同|宛如|仿佛|好像|像是|挂着|戴着|贴着|拿着|举着|盯着|看着|望着|想到|想起|明白|理解|听懂|知道|知道什么叫)\s*(?:[一这那]?[个种丝抹点副份句字]?)?\s*$/;

const EMPHASIS_AFTER_RE =
  /^\s*(?:的(?:意思|含义|称号|名号|字样|二字|三字|四字|一词|状态|概念|感觉|目光|神情|眼神|笑容|姿态|模样|表情|称呼|说法)|二字|三字|四字|一词|字样|之名|之称|之说)/;

const FEMALE_HINT_RE =
  /(?:老板娘|女老板|女掌柜|女侠|女皇|女王|女官|女侍|女仆|女巫|女主|公主|皇后|太后|贵妃|王妃|皇妃|妃子|姑娘|少女|女孩|女子|女人|妇人|老妇|老妪|老奶奶|奶奶|婆婆|阿婆|大娘|大婶|婶婶|阿姨|娘亲|母亲|母后|妈妈|姐姐|师姐|师妹|妹妹|师娘|师母|夫人|小姐|大小姐|千金|丫鬟|丫头|侍女|婢女|修女|圣女|魔女|仙子|仙女|佳人|美人|花魁|舞女|歌姬|太太|女士|\bmrs\.|\bms\.|\bmiss\b|\blady\b|\bqueen\b|\bprincess\b|\bgirl\b|\bwoman\b|\baunt\b|\bmother\b|\bsister\b)/i;

const MALE_HINT_RE =
  /(?:老伯|大叔|大爷|老汉|老者|老头|老翁|老爷子|老爷|男子|男人|少年|青年|小伙|小哥|公子|少爷|师兄|师弟|师叔|师伯|师父|掌门|父王|父亲|爹爹|爹|爸爸|大伯|叔叔|叔|伯|兄长|兄|兄弟|汉子|壮汉|伙计|小二|店小二|老板|掌柜|船夫|车夫|樵夫|渔夫|铁匠|将军|王爷|皇子|皇帝|陛下|神父|骑士|先生|爵士|道长|和尚|僧人|侠客|书生|侍卫|守卫|捕快|\bmr\.|\bsir\b|\blord\b|\bking\b|\bprince\b|\bboy\b|\bman\b|\buncle\b|\bfather\b|\bbrother\b)/i;

// ── Utility Helpers ───────────────────────────────────────────────────────────

function normalizeNameKey(name: string): string {
  return name.trim().toLowerCase();
}

export function isMuteVoiceSpec(value?: string | null): boolean {
  const v = (value ?? "").trim().toLowerCase();
  return v === "mute" || v === "silent" || v === "off" || v === "none";
}

function isKokoroVoiceExpr(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed) return false;
  // Single speaker ID like `zf_003`, `zm_010`, `af_maple`, or blend like `zf_001*0.6+zf_008*0.4`
  return /^(?:[a-z]{2}_[a-z0-9_]+)(?:\s*\*\s*\d+(?:\.\d+)?)?(?:\s*\+\s*[a-z]{2}_[a-z0-9_]+(?:\s*\*\s*\d+(?:\.\d+)?)?)*$/i.test(
    trimmed,
  );
}

function looksLikeAudioPath(value: string): boolean {
  const trimmed = value.trim();
  return (
    /\.(?:wav|mp3|ogg|flac|m4a)$/i.test(trimmed) ||
    trimmed.includes("/") ||
    trimmed.includes("\\")
  );
}

function fnv1a32(input: string): number {
  let hash = 0x811c9dc5;
  for (let i = 0; i < input.length; i++) {
    hash ^= input.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193);
  }
  return hash >>> 0;
}

function escapeRegExp(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function lookupMapCaseInsensitive<T>(
  map: Record<string, T> | null | undefined,
  key: string | null | undefined,
): T | undefined {
  if (!map || !key) return undefined;
  const trimmed = key.trim();
  if (!trimmed) return undefined;
  if (Object.prototype.hasOwnProperty.call(map, trimmed)) {
    return map[trimmed];
  }
  const lower = trimmed.toLowerCase();
  for (const [k, v] of Object.entries(map)) {
    if (k.trim().toLowerCase() === lower) {
      return v;
    }
  }
  return undefined;
}

function namesMatch(a?: string | null, b?: string | null): boolean {
  const na = (a ?? "").trim().toLowerCase();
  const nb = (b ?? "").trim().toLowerCase();
  if (!na || !nb) return false;
  return na === nb;
}

function cleanCandidateSpeaker(raw: string, knownNameSet: Set<string>): string | null {
  let candidate = raw.trim();
  if (!candidate) return null;

  // Strip leading discourse words iteratively (e.g. "一旁的店老板" -> "店老板")
  for (let i = 0; i < 3; i++) {
    const stripped = candidate.replace(LEADING_DISCOURSE_PREFIX_RE, "").trim();
    if (stripped === candidate) break;
    candidate = stripped;
  }

  // Strip trailing possessive / punctuation noise
  candidate = candidate.replace(/[的地得着了过、，,：:]+$/, "").trim();
  if (!candidate) return null;

  const lower = candidate.toLowerCase();
  if (NON_SPEAKER_LABELS.has(lower) || PRONOUN_OR_STOPWORD_SUBJECTS.has(lower)) {
    return null;
  }

  // Exact known name is always accepted
  if (knownNameSet.has(lower)) {
    return candidate;
  }

  // Reject single-char Chinese/ASCII words unless explicitly known (too noisy)
  if (candidate.length < 2) return null;

  // Reject overly long fragments that are likely clauses rather than speaker names
  const isPureCjk = /^[\u4E00-\u9FFF·]+$/.test(candidate);
  if (isPureCjk && candidate.length > 5) return null;
  if (!isPureCjk && candidate.length > 18) return null;

  // Reject fragments containing sentence punctuation or common verb/preposition glue
  if (/[。！？!?;；()（）【】\[\]“”「」『』"]/.test(candidate)) return null;
  if (/^(?:把|被|向|对|朝|往|从|在|跟|和|与|给|让|叫|使|连|竟|却|便|就|才|又|也|还|都|正|已|刚)/.test(candidate)) {
    return null;
  }

  return candidate;
}

/**
 * Infers explicit gender hint from a speaker's name/title (and optionally unambiguous
 * nearby pronoun context in the same paragraph).
 */
export function inferSpeakerGenderHint(
  speakerName: string,
  surroundingText?: string,
): TheaterSpeakerGenderHint {
  const name = speakerName.trim();
  if (!name) return "unknown";

  // Check female-specific terms FIRST so compounds like "老板娘" / "女老板" aren't misclassified by "老板"
  if (FEMALE_HINT_RE.test(name)) return "female";
  if (MALE_HINT_RE.test(name)) return "male";

  // Conservative paragraph-level pronoun check ONLY when one pronoun clearly appears near speaker and the other does not
  if (surroundingText && name.length >= 2) {
    const idx = surroundingText.indexOf(name);
    if (idx >= 0) {
      const windowText = surroundingText.slice(
        Math.max(0, idx - 12),
        Math.min(surroundingText.length, idx + name.length + 28),
      );
      const hasShe = windowText.includes("她");
      const hasHe = windowText.includes("他");
      if (hasShe && !hasHe) return "female";
      if (hasHe && !hasShe) return "male";
    }
  }

  return "unknown";
}

/**
 * Deterministically maps a named NPC onto Kokoro's curated Chinese speaker pool.
 * The same speaker name always receives the same voice ID across segments and sessions.
 */
export function hashSpeakerToKokoroVoice(
  speakerName: string,
  opts?: {
    genderHint?: TheaterSpeakerGenderHint;
    availableVoices?: string[];
    excludeVoices?: string[];
  },
): string {
  const key = normalizeNameKey(speakerName);
  const availSet =
    opts?.availableVoices && opts.availableVoices.length > 0
      ? new Set(opts.availableVoices.map((v) => v.trim()))
      : null;
  const excludeSet = new Set(
    (opts?.excludeVoices ?? []).map((v) => v.trim()).filter(Boolean),
  );

  const filterPool = (pool: readonly string[]): string[] => {
    let list = availSet ? pool.filter((v) => availSet.has(v)) : [...pool];
    if (list.length === 0) list = [...pool];
    const filtered = list.filter((v) => !excludeSet.has(v));
    return filtered.length > 0 ? filtered : list;
  };

  let pool: string[];
  if (opts?.genderHint === "male") {
    pool = filterPool(CURATED_KOKORO_ZH_MALE_VOICES);
  } else if (opts?.genderHint === "female") {
    pool = filterPool(CURATED_KOKORO_ZH_FEMALE_VOICES);
  } else {
    pool = filterPool([
      ...CURATED_KOKORO_ZH_MALE_VOICES,
      ...CURATED_KOKORO_ZH_FEMALE_VOICES,
    ]);
  }

  const hash = fnv1a32(`elaina_npc_voice_v1::${key}`);
  return pool[hash % pool.length] ?? "zm_010";
}

// ── Quote Span Locator & Conservative Speaker Attribution ─────────────────────

interface LocatedQuoteSpan {
  before: string;
  inner: string;
  after: string;
}

function locateQuoteSpanInParagraph(
  cleanedParagraph: string,
  dialogueText: string,
  occurrenceIndex = 0,
): LocatedQuoteSpan | null {
  const target = dialogueText.trim();
  if (!cleanedParagraph || !target) return null;

  const quoteRe = /“([^”]+)”|「([^」]+)」|『([^』]+)』|"([^"\n]+)"/g;
  const matches: LocatedQuoteSpan[] = [];
  let m: RegExpExecArray | null;
  while ((m = quoteRe.exec(cleanedParagraph)) !== null) {
    const inner = (m[1] ?? m[2] ?? m[3] ?? m[4] ?? "").trim();
    if (!inner) continue;
    matches.push({
      before: cleanedParagraph.slice(0, m.index),
      inner,
      after: cleanedParagraph.slice(m.index + m[0].length),
    });
  }

  if (matches.length === 0) return null;

  // Prefer exact inner match first, then substring containment (handles long quotes chunked into multiple segments)
  const exactMatches = matches.filter((q) => q.inner === target);
  if (exactMatches.length > 0) {
    return exactMatches[Math.min(occurrenceIndex, exactMatches.length - 1)] ?? exactMatches[0];
  }

  const containingMatches = matches.filter(
    (q) => q.inner.includes(target) || target.includes(q.inner),
  );
  if (containingMatches.length > 0) {
    return (
      containingMatches[Math.min(occurrenceIndex, containingMatches.length - 1)] ??
      containingMatches[0]
    );
  }

  return null;
}

function isLikelyEmphasisOrScareQuote(span: LocatedQuoteSpan): boolean {
  const inner = span.inner.trim();
  // Emphasis/scare quotes are short terms (<= 4 chars, or <= 6 chars without sentence punctuation)
  if (inner.length === 0 || inner.length > 6) return false;

  const hasSentencePunct = /[。！？!?…]/.test(inner);
  const beforeTail = span.before.slice(-18).trim();
  const afterHead = span.after.slice(0, 14).trim();

  // Explicit meta-linguistic markers like 所谓“规则” / 称为“禁术” / 叫做“星核” / 名为“影阁”
  if (inner.length <= 4 && EMPHASIS_BEFORE_RE.test(beforeTail)) {
    return true;
  }

  // Explicit nominalizer right after short term without sentence punctuation: “规则”二字 / “禁忌”的含义
  if (!hasSentencePunct && inner.length <= 4 && EMPHASIS_AFTER_RE.test(afterHead)) {
    return true;
  }

  // Short <=4-char quote surrounded by non-speech verbs and NOT introduced/followed by any speech verb
  if (
    !hasSentencePunct &&
    inner.length <= 4 &&
    NON_SPEECH_BEFORE_RE.test(beforeTail) &&
    !PRE_QUOTE_SPEECH_TAIL_RE.test(beforeTail) &&
    !POST_QUOTE_SPEECH_VERB_RE.test(afterHead)
  ) {
    return true;
  }

  return false;
}

function matchKnownNameInClause(
  clause: string,
  knownNamesSorted: string[],
  preferEnd: boolean,
): string | null {
  if (knownNamesSorted.length === 0 || !clause.trim()) return null;
  let bestName: string | null = null;
  let bestPos = preferEnd ? -1 : Number.POSITIVE_INFINITY;

  for (const name of knownNamesSorted) {
    const re = new RegExp(escapeRegExp(name), "i");
    if (preferEnd) {
      // Find last occurrence in the clause
      const globalRe = new RegExp(escapeRegExp(name), "gi");
      let m: RegExpExecArray | null;
      let lastIdx = -1;
      while ((m = globalRe.exec(clause)) !== null) {
        lastIdx = m.index;
      }
      if (lastIdx >= 0 && lastIdx > bestPos) {
        bestPos = lastIdx;
        bestName = name;
      }
    } else {
      const m = re.exec(clause);
      if (m && m.index < bestPos) {
        bestPos = m.index;
        bestName = name;
      }
    }
  }
  return bestName;
}

function extractSpeakerFromPreClause(
  beforeText: string,
  knownNamesSorted: string[],
  knownNameSet: Set<string>,
): { speaker: string; reason: string } | null {
  const trimmed = beforeText.trim();
  if (!trimmed) return null;

  // Pattern 1: Explicit bracketed prefix right before the quote: 【店老板】： / [林风]: / （苏晚照）：
  const bracketMatch = trimmed.match(
    /(?:【([^】]{1,16})】|\[([^\]]{1,16})\]|（([^）]{1,16})）)\s*[:：]?\s*$/,
  );
  if (bracketMatch) {
    const rawName = (bracketMatch[1] ?? bracketMatch[2] ?? bracketMatch[3] ?? "").trim();
    const cleaned = cleanCandidateSpeaker(rawName, knownNameSet);
    if (cleaned) {
      return { speaker: cleaned, reason: "bracket_prefix" };
    }
  }

  // Isolate the current sentence right before the quote (after last sentence-ending punctuation or previous quote)
  const sentenceParts = trimmed.split(/[。！？!?…\n”」』"]+/);
  const currentSentence = (sentenceParts[sentenceParts.length - 1] ?? "").trim();
  if (!currentSentence) return null;

  // Pattern 2: Pre-quote explicit speech verb (`苏晚照轻声道：` / `林风摇头道：` / `店老板笑着说道：`)
  // Checked BEFORE bare `Name：` colon prefix so `林风摇头道：` is never misread as a 5-char speaker name.
  if (PRE_QUOTE_SPEECH_TAIL_RE.test(currentSentence)) {
    const beforeVerb = currentSentence.replace(PRE_QUOTE_SPEECH_TAIL_RE, "").trim();
    if (beforeVerb) {
      // 2a. Check known names first in the sentence before the speech verb
      const knownHit = matchKnownNameInClause(beforeVerb, knownNamesSorted, true);
      if (knownHit) {
        return { speaker: knownHit, reason: "pre_verb_known_name" };
      }

      // 2b. Extract subject from the start of the sentence or the clause closest to the speech verb
      const clauses = beforeVerb
        .split(/[，,;；、]+/)
        .map((c) => c.trim())
        .filter(Boolean);

      const candidateClauses = clauses.length > 1 ? [clauses[clauses.length - 1], clauses[0]] : clauses;
      for (const clause of candidateClauses) {
        const strippedAction = clause.replace(ACTION_OR_ADVERB_BOUNDARY_RE, "").trim();
        const cleaned = cleanCandidateSpeaker(strippedAction, knownNameSet);
        if (cleaned) {
          return { speaker: cleaned, reason: "pre_verb_subject" };
        }
      }
    }
    return null;
  }

  // Pattern 3: Direct script-style colon prefix at sentence start: `苏晚照：` / `店老板：`
  const colonPrefixMatch = currentSentence.match(
    /^([\u4E00-\u9FFF·A-Za-z][\u4E00-\u9FFF·A-Za-z0-9_\- ]{0,15})\s*[:：]\s*$/,
  );
  if (colonPrefixMatch) {
    const cleaned = cleanCandidateSpeaker(colonPrefixMatch[1], knownNameSet);
    if (cleaned) {
      return { speaker: cleaned, reason: "colon_prefix" };
    }
  }

  return null;
}

function extractSpeakerFromPostClause(
  afterText: string,
  knownNamesSorted: string[],
  knownNameSet: Set<string>,
): { speaker: string; reason: string } | null {
  const trimmed = afterText.trim();
  if (!trimmed) return null;

  // Take only the immediate sentence right after the closing quote (before next quote or sentence end)
  const firstSentence = trimmed.split(/[。！？!?\n“「『"]+/)[0]?.trim() ?? "";
  if (!firstSentence || firstSentence.length > 44) return null;

  const verbMatch = POST_QUOTE_SPEECH_VERB_RE.exec(firstSentence);
  if (!verbMatch || verbMatch.index === undefined) return null;

  const beforeVerb = firstSentence.slice(0, verbMatch.index).trim();
  if (!beforeVerb) return null;

  // Check known names near the start of the post-quote clause
  const knownHit = matchKnownNameInClause(beforeVerb, knownNamesSorted, false);
  if (knownHit) {
    return { speaker: knownHit, reason: "post_verb_known_name" };
  }

  const clauses = beforeVerb
    .split(/[，,;；、—-]+/)
    .map((c) => c.trim())
    .filter(Boolean);
  for (const clause of clauses) {
    const strippedAction = clause.replace(ACTION_OR_ADVERB_BOUNDARY_RE, "").trim();
    const cleaned = cleanCandidateSpeaker(strippedAction, knownNameSet);
    if (cleaned) {
      return { speaker: cleaned, reason: "post_verb_subject" };
    }
  }

  return null;
}

/**
 * Conservatively infers the explicit speaker for a dialogue span from surrounding narration.
 * Returns `{ speaker: null }` whenever attribution is ambiguous or when the quote is a
 * short emphasis/scare quote (e.g. `所谓“规则”`).
 */
export function inferSpeakerForDialogueSpan(
  input: InferSpeakerInput,
): InferredSpeakerResult {
  const cleanedPara = cleanTextForSpeech(input.paragraphText ?? "");
  const target = (input.dialogueText ?? "").trim();

  if (!cleanedPara || !target) {
    return { speaker: null, isEmphasisQuote: false, confidence: "none", reason: "empty_input" };
  }

  const knownNamesSorted = Array.from(
    new Set(
      (input.knownNames ?? [])
        .map((n) => n.trim())
        .filter((n) => n.length >= 1),
    ),
  ).sort((a, b) => b.length - a.length);
  const knownNameSet = new Set(knownNamesSorted.map(normalizeNameKey));

  const located = locateQuoteSpanInParagraph(cleanedPara, target, input.occurrenceIndex ?? 0);
  if (!located) {
    return { speaker: null, isEmphasisQuote: false, confidence: "none", reason: "span_not_found" };
  }

  // 1. Skip emphasis / scare quotes before attempting attribution
  if (isLikelyEmphasisOrScareQuote(located)) {
    return {
      speaker: null,
      isEmphasisQuote: true,
      confidence: "none",
      reason: "emphasis_quote",
    };
  }

  // 2. Pre-quote explicit attribution (brackets, colon prefix, or pre-quote speech verb)
  const preHit = extractSpeakerFromPreClause(located.before, knownNamesSorted, knownNameSet);
  if (preHit) {
    return {
      speaker: preHit.speaker,
      isEmphasisQuote: false,
      confidence: "explicit",
      reason: preHit.reason,
    };
  }

  // 3. Post-quote explicit attribution (`“……”林风说道。`)
  const postHit = extractSpeakerFromPostClause(located.after, knownNamesSorted, knownNameSet);
  if (postHit) {
    return {
      speaker: postHit.speaker,
      isEmphasisQuote: false,
      confidence: "explicit",
      reason: postHit.reason,
    };
  }

  // 4. Cross-paragraph colon lead-in (`苏晚照轻声道：\n「……」`) when quote opens the paragraph
  if (!located.before.trim() && input.prevParagraphText) {
    const cleanedPrev = cleanTextForSpeech(input.prevParagraphText);
    if (/[:：]\s*$/.test(cleanedPrev)) {
      const prevHit = extractSpeakerFromPreClause(cleanedPrev, knownNamesSorted, knownNameSet);
      if (prevHit) {
        return {
          speaker: prevHit.speaker,
          isEmphasisQuote: false,
          confidence: "explicit",
          reason: `prev_paragraph_${prevHit.reason}`,
        };
      }
    }
  }

  return {
    speaker: null,
    isEmphasisQuote: false,
    confidence: "none",
    reason: "ambiguous",
  };
}

// ── Segment Voice Resolution ──────────────────────────────────────────────────

function isIndexTtsProviderName(provider: string): boolean {
  const p = provider.trim().toLowerCase();
  return p === "indextts25-native" || p === "indextts25" || p === "indextts-2.5";
}

function buildLeadVoiceTarget(
  params: ResolveSpeakerVoiceParams,
  speaker: string | null,
  reason: string,
): ResolvedVoiceTarget {
  const binding = params.charVoiceBinding;
  const bindingProvider = binding?.provider?.trim() || "";
  const bindingLang = binding?.language?.trim().toLowerCase() || "";
  const isBindingIndexTts = isIndexTtsProviderName(bindingProvider);

  // Respect explicit non-IndexTTS card voiceBinding for dialogue (e.g. remote API or Japanese elaina-native-tts)
  if (
    bindingProvider &&
    !isBindingIndexTts &&
    !(bindingProvider === "elaina-native-tts" && (!bindingLang || bindingLang.startsWith("zh")))
  ) {
    return {
      action: "speak",
      speaker,
      role: "lead",
      provider: bindingProvider,
      model: binding?.model?.trim() || undefined,
      language: bindingLang || "zh",
      refAudioPath: binding?.refAudioPath?.trim() || undefined,
      style: binding?.style?.trim() || undefined,
      useIndexEmotion: false,
      reason,
    };
  }

  const useIndexTts =
    params.effectiveEngineMode === "indextts25" ||
    params.effectiveEngineMode === "dual" ||
    isBindingIndexTts;

  if (useIndexTts) {
    return {
      action: "speak",
      speaker,
      role: "lead",
      provider: "indextts25-native",
      model: undefined,
      language: "zh",
      refAudioPath: params.effectiveIndexRefAudioPath,
      style: undefined,
      useIndexEmotion: true,
      reason,
    };
  }

  return {
    action: "speak",
    speaker,
    role: "lead",
    provider: "kokoro-zh-native",
    model: params.dialogueVoice,
    language: "zh",
    refAudioPath: undefined,
    style: undefined,
    useIndexEmotion: false,
    reason,
  };
}

function buildNarratorVoiceTarget(
  params: ResolveSpeakerVoiceParams,
  role: "narrator" | "emphasis_quote",
  reason: string,
): ResolvedVoiceTarget {
  if (params.effectiveEngineMode === "indextts25") {
    return {
      action: "speak",
      speaker: null,
      role,
      provider: "indextts25-native",
      model: undefined,
      language: "zh",
      refAudioPath: params.effectiveIndexRefAudioPath,
      style: undefined,
      useIndexEmotion: true,
      reason,
    };
  }
  return {
    action: "speak",
    speaker: null,
    role,
    provider: "kokoro-zh-native",
    model: params.narratorVoice,
    language: "zh",
    refAudioPath: undefined,
    style: undefined,
    useIndexEmotion: false,
    reason,
  };
}

function resolveMappedVoiceSpec(
  rawSpec: string,
  speaker: string,
  role: "lead" | "user" | "npc",
  params: ResolveSpeakerVoiceParams,
): ResolvedVoiceTarget {
  const spec = rawSpec.trim();
  const lower = spec.toLowerCase();

  if (isMuteVoiceSpec(spec)) {
    return {
      action: "mute",
      speaker,
      role,
      reason: "speaker_voice_map_mute",
    };
  }

  if (lower === "lead" || isIndexTtsProviderName(lower)) {
    return buildLeadVoiceTarget(params, speaker, "speaker_voice_map_lead");
  }

  if (lower === "narrator") {
    return {
      action: "speak",
      speaker,
      role,
      provider: "kokoro-zh-native",
      model: params.narratorVoice,
      language: "zh",
      useIndexEmotion: false,
      reason: "speaker_voice_map_narrator",
    };
  }

  if (lower.startsWith("kokoro:")) {
    const expr = spec.slice("kokoro:".length).trim();
    if (expr) {
      return {
        action: "speak",
        speaker,
        role,
        provider: "kokoro-zh-native",
        model: expr,
        language: "zh",
        useIndexEmotion: false,
        reason: "speaker_voice_map_kokoro",
      };
    }
  }

  if (isKokoroVoiceExpr(spec)) {
    return {
      action: "speak",
      speaker,
      role,
      provider: "kokoro-zh-native",
      model: spec,
      language: "zh",
      useIndexEmotion: false,
      reason: "speaker_voice_map_kokoro",
    };
  }

  if (looksLikeAudioPath(spec) && params.effectiveEngineMode !== "kokoro") {
    return {
      action: "speak",
      speaker,
      role,
      provider: "indextts25-native",
      model: undefined,
      language: "zh",
      refAudioPath: spec,
      useIndexEmotion: true,
      reason: "speaker_voice_map_ref_audio",
    };
  }

  // Unknown non-empty string: pass through to Kokoro model expression safely
  return {
    action: "speak",
    speaker,
    role,
    provider: "kokoro-zh-native",
    model: spec,
    language: "zh",
    useIndexEmotion: false,
    reason: "speaker_voice_map_custom",
  };
}

/**
 * Resolves the target TTS voice/provider (or `"mute"` action) for a Theater reading segment.
 * - Preserves single-voice behavior verbatim when `multiSpeakerEnabled` is false.
 * - When enabled, applies conservative speaker attribution -> explicit `speakerVoiceMap` ->
 *   primary `charName` -> `guestCardVoices` -> `userName` -> deterministic Kokoro NPC hash.
 */
export function resolveSegmentSpeakerVoice(
  params: ResolveSpeakerVoiceParams,
): ResolvedVoiceTarget {
  const { segment } = params;

  // 1. Narration always follows narration track
  if (segment.kind !== "dialogue") {
    return buildNarratorVoiceTarget(params, "narrator", "narration_track");
  }

  // 2. Single-voice default when multi-speaker casting is disabled
  if (!params.multiSpeakerEnabled) {
    return buildLeadVoiceTarget(params, params.charName?.trim() || null, "single_voice_default");
  }

  // 3. Collect known names to help conservative attribution match multi-char names accurately
  const knownNames: string[] = [];
  if (params.charName?.trim()) knownNames.push(params.charName.trim());
  if (params.userName?.trim()) knownNames.push(params.userName.trim());
  if (params.speakerVoiceMap) {
    for (const k of Object.keys(params.speakerVoiceMap)) {
      const clean = k.trim();
      if (clean && clean !== "__user__") knownNames.push(clean);
    }
  }
  if (params.guestCardVoices) {
    for (const k of Object.keys(params.guestCardVoices)) {
      const clean = k.trim();
      if (clean) knownNames.push(clean);
    }
  }

  // 4. Determine speaker conservatively
  let speaker = params.explicitSpeaker?.trim() || null;
  let isEmphasisQuote = false;
  if (!speaker && params.paragraphText) {
    const inferred = inferSpeakerForDialogueSpan({
      dialogueText: segment.text,
      paragraphText: params.paragraphText,
      prevParagraphText: params.prevParagraphText,
      knownNames,
    });
    speaker = inferred.speaker;
    isEmphasisQuote = inferred.isEmphasisQuote;
  }

  // Emphasis / scare quote embedded in prose -> read seamlessly on narrator track
  if (isEmphasisQuote) {
    return buildNarratorVoiceTarget(params, "emphasis_quote", "emphasis_quote_narrator");
  }

  // Ambiguous speaker -> safely fall back to primary lead voice (never randomly flip gender)
  if (!speaker) {
    return buildLeadVoiceTarget(params, params.charName?.trim() || null, "ambiguous_fallback_lead");
  }

  const isLead = namesMatch(speaker, params.charName);
  const isUser = namesMatch(speaker, params.userName);

  // 5. Explicit session speakerVoiceMap override
  const mappedSpec =
    lookupMapCaseInsensitive(params.speakerVoiceMap, speaker) ??
    (isUser ? lookupMapCaseInsensitive(params.speakerVoiceMap, "__user__") : undefined);
  if (typeof mappedSpec === "string" && mappedSpec.trim()) {
    return resolveMappedVoiceSpec(
      mappedSpec,
      speaker,
      isLead ? "lead" : isUser ? "user" : "npc",
      params,
    );
  }

  // 6. Primary lead character -> routes to card voiceBinding / IndexTTS-2.5
  if (isLead) {
    return buildLeadVoiceTarget(params, speaker, "primary_lead_match");
  }

  // 7. Co-starring guest card voiceBinding
  const guestBinding = lookupMapCaseInsensitive(params.guestCardVoices, speaker);
  if (guestBinding) {
    const guestProvider = guestBinding.provider?.trim() || "";
    const guestLang = guestBinding.language?.trim().toLowerCase() || "zh";
    const guestIsIndex =
      isIndexTtsProviderName(guestProvider) ||
      (!guestProvider && Boolean(guestBinding.refAudioPath?.trim()));

    if (guestIsIndex && params.effectiveEngineMode !== "kokoro" && guestBinding.refAudioPath?.trim()) {
      return {
        action: "speak",
        speaker,
        role: "guest",
        provider: "indextts25-native",
        model: undefined,
        language: "zh",
        refAudioPath: guestBinding.refAudioPath.trim(),
        style: undefined,
        useIndexEmotion: true,
        reason: "guest_card_indextts",
      };
    }

    if (guestProvider && !guestIsIndex) {
      return {
        action: "speak",
        speaker,
        role: "guest",
        provider: guestProvider,
        model: guestBinding.model?.trim() || undefined,
        language: guestLang,
        refAudioPath: guestBinding.refAudioPath?.trim() || undefined,
        style: guestBinding.style?.trim() || undefined,
        useIndexEmotion: false,
        reason: "guest_card_binding",
      };
    }
  }

  // 8. Player `userName` (deterministic dedicated Kokoro voice when not explicitly mapped/muted)
  if (isUser) {
    const genderHint = inferSpeakerGenderHint(speaker, params.paragraphText);
    const voice = hashSpeakerToKokoroVoice(speaker, {
      genderHint: genderHint === "unknown" ? "male" : genderHint,
      availableVoices: params.availableKokoroVoices,
      excludeVoices: [params.narratorVoice, params.dialogueVoice],
    });
    return {
      action: "speak",
      speaker,
      role: "user",
      provider: "kokoro-zh-native",
      model: voice,
      language: "zh",
      useIndexEmotion: false,
      reason: "player_default_kokoro",
    };
  }

  // 9. Named NPC -> deterministic hash onto Kokoro's curated Chinese zm_* / zf_* pool
  const genderHint = inferSpeakerGenderHint(speaker, params.paragraphText);
  const npcVoice = hashSpeakerToKokoroVoice(speaker, {
    genderHint,
    availableVoices: params.availableKokoroVoices,
    excludeVoices: [params.narratorVoice, params.dialogueVoice],
  });

  return {
    action: "speak",
    speaker,
    role: "npc",
    provider: "kokoro-zh-native",
    model: npcVoice,
    language: "zh",
    useIndexEmotion: false,
    reason: `npc_hash_${genderHint}`,
  };
}
