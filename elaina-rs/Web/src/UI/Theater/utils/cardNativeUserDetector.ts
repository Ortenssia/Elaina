import type { TheaterCharacterCard, TheaterLorebookEntry } from "../../../Service/theaterApi";

export interface CardNativeUserProfile {
  source: string;
  detectedName: string | null;
}

type NameCandidateStatus =
  | { kind: "concrete"; name: string }
  | { kind: "dynamic" }
  | { kind: "rejected" };

type NameExtractOutcome =
  | { kind: "found"; name: string }
  | { kind: "explicit_dynamic" }
  | { kind: "none" };

const RULE_OR_NPC_TITLE_RE =
  /(规则|审查|机制|协议|指南|好感|关系|住处|阶段|支线|防媚|与\s*user|对\s*user|彩蛋女主|女主动线|女主档案|女主简介|\[绿灯[·.]女主\]|主角团|主动出击|攻略|反攻|小名|称呼|体质|外挂|能力|plan\s*b|mvu_plot|ejs)/i;

const EXPLICIT_USER_TITLE_RE =
  /(?:^[\s【\[\(（]*(?:\{\{\s*user\s*\}\}|user|user[_·\-\s]?(?:档案|设定|信息|人设|基础|基础信息|基本信息|身份|资料|profile)|user(?:\s*[（(][^）)]{1,14}[）)])+|玩家(?:[_·\-\s]?(?:设定|档案|信息|资料|人设|基础信息|基本信息|角色|身份))|主角(?:[_·\-\s]?(?:设定|档案|基础信息|基本信息|信息|资料|人设|身份|介绍|背景|面板|状态|档案卡|说明|概览))?|主角\s*[：:·]\s*[\u4e00-\u9fa5A-Za-z]{2,12}|主人公(?:[_·\-\s]?(?:设定|档案|基础信息|基本信息|资料|人设))?|(?:男|女)版\s*\{\{\s*user\s*\}\}|(?:男主|女主|女主角)(?:[_·\-\s]?(?:设定|档案|基础信息|基本信息|人设))|s\d+\s*主角[^\s（(]{1,8})(?:\s*[（(][^）)]{1,14}[）)])*[\s】\]\)）]*$|\{\{\s*user\s*\}\}\s*(?:档案|设定|身份|[·|｜])|\[二选一[^\]]*\]\s*\{\{\s*user\s*\}\})/i;

const USER_BODY_TAG_RE =
  /(?:<(?:role_user|sample_user|角色设定--\{\{\s*user\s*\}\})|<character_basic\s+character="(?:<user>|\{\{\s*user\s*\}\}|主角)")/i;

const PROFILE_FIELD_RE =
  /(姓名|性别|年龄|身份|外貌|体型|背景|职业|身高|三围|罩杯|name\s*[:：]|age\s*[:：]|gender\s*[:：]|角色档案|基础信息|你是\{\{\s*user\s*\}\}|扮演主角|你扮演|家族|血脉|少爷|大小姐|太后|女帝|弟子|公主|皇子|皇帝)/i;

const OPTIONAL_EXAMPLE_RE =
  /(这是示例主角|用自定义主角时以你填报的档案为准|忽略本条目)/;

const DESC_FIXED_PROTAG_RE =
  /(女性主角视角|女主视角|男性主角视角|男主视角|user\s*设定\s*[:：]|玩家设定\s*[:：]|主角设定\s*[:：]|【主角[：:][^\n】]{1,20}】|扮演主角[\u4e00-\u9fa5A-Za-z]{1,8}|你是\{\{\s*user\s*\}\}[，,]\s*\d+岁)/i;

const OPENING_CREATOR_NAME_RE =
  /(?:开局表单|开场表单|角色创建|创角|捏人|自定义开局|自由开局|开局问卷|开局定制台|玩家形象自定义|开局设定|开局页面|开局首页|开局页|开局导演|开局正则|char_creator|character_creation|opening_?wizard)/i;

const OPENING_PLACEHOLDER_RE =
  /(?:<OpeningPlaceHolder\s*\/?>|<OpeningPagePlaceHolder\s*\/?>|<MesuOpeningPagePlaceHolder\s*\/?>|<CreateCardPlaceHolder\s*\/?>|<character_creation\b|<char_creator\b|<sl-opening-wizard\b|<start_screen\b|<GX3:FORM\s*\/?>|【CharacterCreationImpl】|<自定义开局>|<黑堕航线开局定制台|<dy_open\b)/i;

const INTERACTIVE_FORM_UI_RE =
  /(?:<(?:input|textarea|select)\b|(?:createElementVNode|createElementBlock|createElement|h)\s*\(\s*["'](?:input|textarea|select)["']|onUpdate:modelValue|\bplaceholder\s*[:=])/i;

const PROTAG_OR_SETUP_CUE_RE =
  /(?:姓名|名字|角色名|主角|昵称|玩家|身份|性别|年龄|外貌|性格|开局|自定义|人设|背景|档案|进入|开始|确认|提交|name|nickname|gender|persona|profile|start)/i;

const EXCLUDE_HIDE_ONLY_RE =
  /(?:^对AI隐藏|隐藏.*(?:表单|开局|变量)|收起|清理|省Token|回执美化)/i;

const DYNAMIC_EXACT_CJK = new Set([
  "主角",
  "玩家",
  "女主",
  "男主",
  "女主角",
  "男主角",
  "主人公",
  "用户",
  "未知",
  "待定",
  "未定",
  "自定义",
  "自定",
  "无名",
  "无名氏",
  "无",
  "暂无",
  "略",
  "默认",
  "本人",
  "自己",
  "你",
  "我",
  "他",
  "她",
]);

const DYNAMIC_EXACT_ASCII = new Set([
  "user",
  "player",
  "protagonist",
  "mc",
  "unknown",
  "custom",
  "tbd",
  "none",
  "null",
  "n/a",
  "default",
  "anonymous",
  "unnamed",
  "self",
  "you",
]);

const DYNAMIC_SUBSTRS = [
  "自定义",
  "自行",
  "自拟",
  "填报",
  "待定",
  "未定",
  "未知",
  "由用户",
  "由玩家",
];

const EXACT_CJK_BLOCKLIST = new Set([
  "设定",
  "档案",
  "基础信息",
  "基本信息",
  "信息",
  "资料",
  "介绍",
  "背景",
  "人设",
  "面板",
  "状态",
  "身份",
  "卡",
  "说明",
  "模板",
  "概览",
  "档案卡",
  "属性",
  "详情",
  "配置",
  "指南",
  "基础",
  "核心",
  "简介",
  "视角",
  "人物",
  "角色",
  "条目",
  "词条",
  "规则",
  "机制",
  "协议",
  "系统",
  "摘要",
  "总结",
  "备注",
  "注释",
  "常驻",
  "示例",
  "样本",
  "测试",
  "标题",
  "名称",
  "姓名",
  "名字",
  "称呼",
  "全名",
  "真名",
  "本名",
  "线",
  "路线",
  "分支",
  "开局",
  "开场",
  "主线",
  "支线",
  "男性",
  "女性",
  "男",
  "女",
  "少爷",
  "大小姐",
  "太后",
  "女帝",
  "皇帝",
  "太子",
  "公主",
  "皇子",
  "师尊",
  "弟子",
  "勇者",
  "骑士",
  "魔王",
  "人类",
  "魅魔",
  "学生",
  "少年",
  "少女",
  "青年",
  "男孩",
  "女孩",
  "男子",
  "女子",
  "普通人",
  "穿越者",
  "冒险者",
  "旅人",
  "老师",
  "医生",
  "奴隶",
  "仆人",
  "女仆",
  "管家",
  "一名",
  "一个",
  "一位",
  "某人",
  "某个",
  "年轻",
  "性别",
  "年龄",
  "身高",
  "体重",
  "外貌",
  "性格",
  "职业",
  "种族",
  "境界",
  "修为",
  "体质",
  "血脉",
  "技能",
  "武器",
  "装备",
  "爱好",
  "弱点",
  "经历",
  "关系",
  "住处",
  "居所",
]);

const CJK_METADATA_SUBSTRS = [
  "设定",
  "档案",
  "信息",
  "资料",
  "介绍",
  "背景",
  "人设",
  "面板",
  "状态",
  "身份",
  "说明",
  "模板",
  "概览",
  "属性",
  "详情",
  "配置",
  "指南",
  "基础",
  "基本",
  "简介",
  "视角",
  "规则",
  "机制",
  "协议",
  "摘要",
  "备注",
  "词条",
  "条目",
  "示例",
  "默认",
  "常驻",
  "姓名",
  "名字",
  "名称",
  "称呼",
  "角色",
  "人物",
  "玩家",
  "主角",
  "女主",
  "男主",
  "用户",
  "路线",
  "分支",
  "开局",
  "开场",
];

const CJK_ROLE_PREFIXES = ["一名", "一个", "一位", "某个", "年轻", "普通", "人类", "帝国"];

const CJK_ROLE_SUFFIXES = [
  "太后",
  "女帝",
  "皇帝",
  "太子",
  "公主",
  "皇子",
  "师尊",
  "弟子",
  "勇者",
  "骑士",
  "魔王",
  "学生",
  "少年",
  "少女",
  "魅魔",
  "女仆",
  "奴隶",
  "少爷",
  "小姐",
];

const ASCII_BLOCKLIST = new Set([
  "user",
  "player",
  "protagonist",
  "mc",
  "hero",
  "heroine",
  "unknown",
  "custom",
  "tbd",
  "none",
  "null",
  "default",
  "anonymous",
  "unnamed",
  "profile",
  "info",
  "information",
  "setting",
  "settings",
  "status",
  "sheet",
  "card",
  "template",
  "overview",
  "detail",
  "details",
  "config",
  "guide",
  "bio",
  "background",
  "identity",
  "basic",
  "meta",
  "data",
  "stats",
  "attribute",
  "attributes",
  "description",
  "character",
  "persona",
  "summary",
  "male",
  "female",
  "boy",
  "girl",
  "man",
  "woman",
  "human",
  "elf",
  "demon",
  "succubus",
  "student",
  "prince",
  "princess",
  "empress",
  "emperor",
  "knight",
  "traveler",
  "adventurer",
  "orphan",
  "maid",
  "servant",
  "master",
  "lord",
  "lady",
  "example",
  "sample",
  "test",
  "route",
  "branch",
  "opening",
  "name",
  "title",
  "role",
]);

const ASCII_STOPWORDS = new Set([
  "a",
  "an",
  "the",
  "of",
  "is",
  "are",
  "was",
  "were",
  "be",
  "to",
  "in",
  "on",
  "at",
  "for",
  "from",
  "with",
  "by",
  "or",
  "and",
  "as",
  "your",
  "my",
  "his",
  "her",
  "this",
  "that",
  "who",
  "young",
  "old",
  "new",
]);

const PURE_HAN_NAME_RE = /^[\p{Script=Han}]{2,4}(?:[·・][\p{Script=Han}]{2,4})?$/u;
const PURE_LATIN_NAME_RE = /^[A-Za-z][A-Za-z'-]{1,15}(?: [A-Za-z][A-Za-z'-]{1,15}){0,2}$/;
const INVALID_CHAR_RE = /[0-9<>{}\[\]():：=#*_\\/]/;

function isDynamicProtagonistPlaceholder(candidate: string): boolean {
  const trimmed = candidate.trim();
  if (!trimmed) return false;
  const lower = trimmed.toLowerCase();
  if (
    trimmed.includes("{{") ||
    trimmed.includes("}}") ||
    lower.includes("<user>") ||
    lower.includes("<char>")
  ) {
    return true;
  }
  if (DYNAMIC_EXACT_CJK.has(trimmed) || DYNAMIC_EXACT_ASCII.has(lower)) {
    return true;
  }
  return DYNAMIC_SUBSTRS.some((kw) => trimmed.includes(kw));
}

function isSectionMetadataOrGenericRoleName(candidate: string): boolean {
  const trimmed = candidate.trim();
  if (!trimmed) return true;
  if (EXACT_CJK_BLOCKLIST.has(trimmed)) return true;
  if (CJK_METADATA_SUBSTRS.some((kw) => trimmed.includes(kw))) return true;
  if (CJK_ROLE_PREFIXES.some((p) => trimmed.startsWith(p))) return true;
  if (CJK_ROLE_SUFFIXES.some((s) => trimmed.endsWith(s))) return true;

  const lower = trimmed.toLowerCase();
  if (ASCII_BLOCKLIST.has(lower)) return true;
  if (/^[\x00-\x7F]+$/.test(lower)) {
    for (const word of lower.split(/\s+/)) {
      if (ASCII_BLOCKLIST.has(word) || ASCII_STOPWORDS.has(word)) {
        return true;
      }
    }
  }
  return false;
}

function stripOuterNameDecorations(raw: string): string {
  let s = raw.trim();
  const pairs: ReadonlyArray<[string, string]> = [
    ['"', '"'],
    ["'", "'"],
    ["“", "”"],
    ["「", "」"],
    ["『", "』"],
    ["《", "》"],
    ["【", "】"],
    ["(", ")"],
    ["（", "）"],
  ];
  for (;;) {
    const before = s;
    if (s.startsWith("**") && s.endsWith("**") && s.length > 4) {
      s = s.slice(2, -2).trim();
    }
    for (const [l, r] of pairs) {
      if (s.startsWith(l) && s.endsWith(r) && s.length > l.length + r.length) {
        const inner = s.slice(l.length, s.length - r.length);
        if (!inner.includes(l) && !inner.includes(r)) {
          s = inner.trim();
        }
      }
    }
    if (s === before) break;
  }
  return s;
}

function primaryNameSegment(raw: string): string {
  const trimmed = stripOuterNameDecorations(raw);
  if (!trimmed) return "";
  if (trimmed.startsWith("{{") || trimmed.startsWith("<")) {
    return trimmed;
  }
  const splitChars = new Set([
    "(",
    "（",
    "|",
    "｜",
    "/",
    "、",
    ",",
    "，",
    ";",
    "；",
    "。",
    "!",
    "！",
    "?",
    "？",
    "\t",
    "—",
  ]);
  let end = trimmed.length;
  for (let i = 0; i < trimmed.length; i += 1) {
    const ch = trimmed[i];
    if (splitChars.has(ch) && i > 0) {
      end = i;
      break;
    }
    if (
      ch === "-" &&
      (trimmed.startsWith("--", i) ||
        (i > 0 && trimmed[i - 1] === " " && trimmed[i + 1] === " "))
    ) {
      end = i;
      break;
    }
  }
  return stripOuterNameDecorations(trimmed.slice(0, end));
}

function classifyProtagonistNameValue(raw: string): NameCandidateStatus {
  const rawTrimmed = raw.trim();
  if (!rawTrimmed) return { kind: "rejected" };

  const primary = primaryNameSegment(rawTrimmed);
  if (
    isDynamicProtagonistPlaceholder(primary) ||
    (!primary && isDynamicProtagonistPlaceholder(rawTrimmed))
  ) {
    return { kind: "dynamic" };
  }
  if (!primary) return { kind: "rejected" };
  if (INVALID_CHAR_RE.test(primary)) return { kind: "rejected" };
  if (isSectionMetadataOrGenericRoleName(primary)) return { kind: "rejected" };

  if (PURE_HAN_NAME_RE.test(primary)) {
    return { kind: "concrete", name: primary };
  }
  if (primary.length <= 28 && PURE_LATIN_NAME_RE.test(primary)) {
    const words = primary.split(" ");
    if (words.length === 1 || /^[A-Z]/.test(words[0])) {
      return { kind: "concrete", name: primary };
    }
  }
  return { kind: "rejected" };
}

function extractProtagonistNameFromBody(text: string): NameExtractOutcome {
  const explicitFieldRe =
    /(?:(?:^|[\r\n\s\-•*·>|｜，,。；;：:【\[（(])\*{0,2}(?:角色姓名|角色名称|主角名称|主角名|玩家名称|玩家名|姓名|名字|全名|真名|本名)\*{0,2}\s*[:：]|(?:^|[\r\n])[\s\-•*·>#\[]*\*{0,2}(?:full\s+name|chinese\s+name|character\s+name|name)\*{0,2}\s*[:：])[ \t]*([^\r\n]*)/gim;

  for (const match of text.matchAll(explicitFieldRe)) {
    const rawVal = (match[1] ?? "").trim();
    if (!rawVal) continue;
    const status = classifyProtagonistNameValue(rawVal);
    if (status.kind === "concrete") {
      return { kind: "found", name: status.name };
    }
    if (status.kind === "dynamic") {
      return { kind: "explicit_dynamic" };
    }
    return { kind: "none" };
  }

  const structuredPatterns: ReadonlyArray<RegExp> = [
    /^[ \t]*([^\r\n|｜]{2,20})[ \t]*[｜|][ \t]*主角[ \t]*[｜|][ \t]*\{\{\s*user\s*\}\}/gm,
    /【主角[：:]\s*([^】\r\n]{1,24})\s*】/g,
    /^[ \t]*#+\s*主角档案\s+([^\r\n]{1,24})/gm,
    /(?:你扮演主角|扮演主角|你扮演)\s*[「『“"《]?([\p{Script=Han}]{2,4}|[A-Z][A-Za-z'-]{1,15}(?: [A-Z][A-Za-z'-]{1,15})?)[」』”"》]?(?:$|[，,。；;！!？?（(\s|｜\r\n])/gu,
  ];

  for (const re of structuredPatterns) {
    for (const match of text.matchAll(re)) {
      const candidate = match[1] ?? "";
      const status = classifyProtagonistNameValue(candidate);
      if (status.kind === "concrete") {
        return { kind: "found", name: status.name };
      }
      if (status.kind === "dynamic") {
        return { kind: "explicit_dynamic" };
      }
    }
  }

  return { kind: "none" };
}

function extractProtagonistNameFromTitle(title: string): string | null {
  const trimmed = title.trim();
  if (!trimmed) return null;
  const patterns: ReadonlyArray<RegExp> = [
    /^【主角[：:]\s*([^】]{1,24})\s*】$/,
    /^#+\s*主角档案\s+([^\r\n]{1,24})$/,
    /^([^\r\n|｜]{2,20})\s*[｜|]\s*主角(?:\s*[｜|]\s*\{\{\s*user\s*\}\})?$/,
    /^(?:S\d+\s*)?主角\s*[：:·\-_\s]?\s*([^\s（(）)|｜【】\[\]]{2,20})(?:\s*[（(｜|]|$)/i,
  ];
  for (const re of patterns) {
    const match = trimmed.match(re);
    if (match?.[1]) {
      const status = classifyProtagonistNameValue(match[1]);
      if (status.kind === "concrete") {
        return status.name;
      }
    }
  }
  return null;
}

function extractConcreteProtagonistNameForEntry(title: string, content: string): string | null {
  const bodyOutcome = extractProtagonistNameFromBody(content);
  if (bodyOutcome.kind === "found") return bodyOutcome.name;
  if (bodyOutcome.kind === "explicit_dynamic") return null;
  return extractProtagonistNameFromTitle(title);
}

function extractConcreteProtagonistName(text: string): string | null {
  const bodyOutcome = extractProtagonistNameFromBody(text);
  return bodyOutcome.kind === "found" ? bodyOutcome.name : null;
}

function cleanTextForLorebookScan(raw: string): string {
  let text = raw.includes("<")
    ? raw.replace(/<(?:style|script)\b[^>]*>[\s\S]*?<\/(?:style|script)\s*>/gi, "")
    : raw;
  text = text.replace(/\[STATUS\][\s\S]*?\[\/STATUS\]/gi, "");
  if (text.includes("<")) {
    text = text.replace(/<[^>]+>/g, "");
  }
  return text.trim();
}

function escapeRegexLiteral(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function parseJsRegexLiteral(key: string): { pattern: string; flags: string } | null {
  if (!key.startsWith("/")) return null;
  const lastSlash = key.lastIndexOf("/");
  if (lastSlash <= 1) return null;
  const pattern = key.slice(1, lastSlash);
  const rawFlags = key.slice(lastSlash + 1);
  if (!/^[igmus]*$/.test(rawFlags)) return null;
  // Strip `g` so RegExp.test() stays stateless.
  const flags = rawFlags.replace(/g/g, "");
  return { pattern, flags };
}

function expandLorebookKeyCharMacro(
  key: string,
  escapeForRegex: boolean,
  charName: string,
): string {
  if (!key.includes("{{") || !charName.trim()) return key;
  const replacement = escapeForRegex ? escapeRegexLiteral(charName.trim()) : charName.trim();
  return key.replace(/\{\{\s*char\s*\}\}/gi, replacement);
}

function keyMatchesOpening(
  rawKey: string,
  useRegex: boolean,
  caseSensitive: boolean,
  matchWholeWords: boolean,
  charName: string,
  haystackRaw: string,
  haystackLower: string,
): boolean {
  const parsedLiteral = parseJsRegexLiteral(rawKey);
  const isRegexKey = useRegex || parsedLiteral !== null;
  const expanded = expandLorebookKeyCharMacro(rawKey, isRegexKey, charName);

  const literalAfterExpand = parseJsRegexLiteral(expanded);
  if (literalAfterExpand) {
    try {
      return new RegExp(literalAfterExpand.pattern, literalAfterExpand.flags).test(haystackRaw);
    } catch {
      return false;
    }
  }
  if (useRegex) {
    try {
      return new RegExp(expanded, caseSensitive ? "" : "i").test(haystackRaw);
    } catch {
      return false;
    }
  }
  if (matchWholeWords) {
    const leftAsciiWord = /^[A-Za-z0-9_]/.test(expanded);
    const rightAsciiWord = /[A-Za-z0-9_]$/.test(expanded);
    if (leftAsciiWord || rightAsciiWord) {
      const escaped = escapeRegexLiteral(expanded);
      const pat = `${leftAsciiWord ? "\\b" : ""}${escaped}${rightAsciiWord ? "\\b" : ""}`;
      try {
        return new RegExp(pat, caseSensitive ? "" : "i").test(haystackRaw);
      } catch {
        return false;
      }
    }
  }
  if (caseSensitive) {
    return haystackRaw.includes(expanded);
  }
  return haystackLower.includes(expanded.toLowerCase());
}

function conditionalEntryMatchesOpening(
  entry: TheaterLorebookEntry,
  cleanedOpening: string,
  cleanedOpeningLower: string,
  charName: string,
): boolean {
  if (entry.enabled === false || !cleanedOpening) return false;
  if (typeof entry.delayUntilRecursion === "number" && entry.delayUntilRecursion > 0) {
    return false;
  }
  if (entry.useProbability && (entry.probability ?? 100) === 0) {
    return false;
  }
  const primaryKeys = (entry.keys ?? []).map((k) => k.trim()).filter(Boolean);
  if (primaryKeys.length === 0) return false;

  const useRegex = Boolean(entry.useRegex);
  const caseSensitive = Boolean(entry.caseSensitive);
  const matchWholeWords = Boolean(entry.matchWholeWords);

  const testKey = (k: string) =>
    keyMatchesOpening(
      k,
      useRegex,
      caseSensitive,
      matchWholeWords,
      charName,
      cleanedOpening,
      cleanedOpeningLower,
    );

  if (!primaryKeys.some(testKey)) return false;

  if (!entry.selective) return true;
  const secondaryKeys = (entry.secondaryKeys ?? []).map((k) => k.trim()).filter(Boolean);
  if (secondaryKeys.length === 0) return true;

  const logic = entry.selectiveLogic ?? "and_any";
  switch (logic) {
    case "and_any":
      return secondaryKeys.some(testKey);
    case "and_all":
      return secondaryKeys.every(testKey);
    case "not_any":
      return !secondaryKeys.some(testKey);
    case "not_all":
      return !secondaryKeys.every(testKey);
    default:
      return secondaryKeys.some(testKey);
  }
}

/**
 * Mirrors Rust `detect_card_native_user_profile_for_opening` so Theater UI warns
 * consistently with backend persona auto-selection across single- and multi-opening cards.
 *
 * - Omit `openingText` (`undefined`) to fall back to `card.firstMes` (opening 0).
 * - Pass `openingText: null` or `""` to evaluate constant entries + card description only.
 * - Pass the active opening/first-turn text to evaluate conditional (`constant: false`)
 *   protagonist lorebook entries against that opening strictly read-only.
 */
export function detectCardNativeUserProfile(
  card: TheaterCharacterCard | null | undefined,
  openingText?: string | null,
): CardNativeUserProfile | null {
  if (!card) return null;

  const effectiveOpening =
    openingText === undefined ? (card.firstMes?.trim() ? card.firstMes : "") : (openingText ?? "");
  const cleanedOpening = cleanTextForLorebookScan(effectiveOpening);
  const cleanedOpeningLower = cleanedOpening.toLowerCase();
  const charName = card.name ?? "";

  const matchedConditional: TheaterLorebookEntry[] = [];
  const constantEntries: TheaterLorebookEntry[] = [];

  for (const entry of card.lorebook ?? []) {
    if (entry.enabled === false) continue;
    const title = (entry.name ?? "").trim();
    const content = (entry.content ?? "").trim();
    if (!content || OPTIONAL_EXAMPLE_RE.test(content)) continue;
    if (title && RULE_OR_NPC_TITLE_RE.test(title)) continue;

    const titleMatches = Boolean(title && EXPLICIT_USER_TITLE_RE.test(title));
    const bodyTagMatches = USER_BODY_TAG_RE.test(content);
    if (!((titleMatches && PROFILE_FIELD_RE.test(content)) || bodyTagMatches)) {
      continue;
    }

    if (entry.constant) {
      constantEntries.push(entry);
    } else if (
      conditionalEntryMatchesOpening(entry, cleanedOpening, cleanedOpeningLower, charName)
    ) {
      matchedConditional.push(entry);
    }
  }

  const chosen = matchedConditional[0] ?? constantEntries[0];
  if (chosen) {
    const title = (chosen.name ?? "").trim();
    const content = (chosen.content ?? "").trim();
    return {
      source: title ? `世界书「${title}」` : "卡内世界书",
      detectedName: extractConcreteProtagonistNameForEntry(title, content),
    };
  }

  for (const [label, text] of [
    ["角色设定", card.description ?? ""],
    ["场景设定", card.scenario ?? ""],
  ] as const) {
    const match = text.match(DESC_FIXED_PROTAG_RE);
    if (match) {
      return {
        source: `${label}「${match[0].trim().slice(0, 18)}」`,
        detectedName: extractConcreteProtagonistName(text),
      };
    }
  }

  const rawOpening = effectiveOpening.trim();
  if (rawOpening) {
    const creatorSource = detectInteractiveOpeningCreatorForOpening(card, rawOpening);
    if (creatorSource) {
      return {
        source: creatorSource,
        detectedName: null,
      };
    }
  }

  return null;
}

function regexScriptMatchesRawOpening(findRegex: string, rawOpening: string): boolean {
  const trimmed = findRegex.trim();
  if (!trimmed || !rawOpening) return false;
  const parsed = parseJsRegexLiteral(trimmed);
  if (parsed) {
    try {
      return new RegExp(parsed.pattern, parsed.flags).test(rawOpening);
    } catch {
      return false;
    }
  }
  if (rawOpening.includes(trimmed)) return true;
  try {
    return new RegExp(trimmed, "i").test(rawOpening);
  } catch {
    return false;
  }
}

function detectInteractiveOpeningCreatorForOpening(
  card: TheaterCharacterCard,
  rawOpening: string,
): string | null {
  for (const script of card.regexScripts ?? []) {
    if (script.enabled === false) continue;
    if (script.promptOnly && !script.markdownOnly) continue;
    const rName = (script.name ?? "").trim();
    if (rName && EXCLUDE_HIDE_ONLY_RE.test(rName)) continue;
    const find = (script.findRegex ?? "").trim();
    const rep = script.replaceString ?? "";
    if (rep.length < 120) continue;
    if (!(OPENING_CREATOR_NAME_RE.test(rName) || OPENING_PLACEHOLDER_RE.test(find))) continue;
    if (!regexScriptMatchesRawOpening(find, rawOpening)) continue;
    if (!INTERACTIVE_FORM_UI_RE.test(rep) || !PROTAG_OR_SETUP_CUE_RE.test(rep)) continue;
    return rName ? `开局创角界面「${rName}」` : "开局创角界面";
  }

  if (
    rawOpening.length >= 120 &&
    INTERACTIVE_FORM_UI_RE.test(rawOpening) &&
    PROTAG_OR_SETUP_CUE_RE.test(rawOpening) &&
    (OPENING_CREATOR_NAME_RE.test(rawOpening) || OPENING_PLACEHOLDER_RE.test(rawOpening))
  ) {
    return "开局创角界面";
  }

  return null;
}
