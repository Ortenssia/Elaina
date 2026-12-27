import type { TheaterCharacterCard } from "../../../Service/theaterApi";

export interface CardNativeUserProfile {
  source: string;
  detectedName: string | null;
}

const RULE_OR_NPC_TITLE_RE =
  /(规则|审查|机制|协议|指南|好感|关系|住处|阶段|支线|防媚|与\s*user|对\s*user|彩蛋女主|女主动线|女主档案|女主简介|\[绿灯[·.]女主\]|主角团|主动出击|攻略|反攻|小名|称呼|体质|外挂|能力|plan\s*b|mvu_plot|ejs)/i;

const EXPLICIT_USER_TITLE_RE =
  /(?:^[\s【\[\(（]*(?:\{\{\s*user\s*\}\}|user|user[_·\-\s]?(?:档案|设定|信息|人设|基础|基础信息|身份|profile)|user(?:\s*[（(][^）)]{1,14}[）)])+|玩家(?:设定|档案|信息|角色)|主角(?:设定|档案|基础信息|_基础信息|-基础信息)?|主人公(?:设定|档案)?|(?:男|女)版\s*\{\{\s*user\s*\}\}|(?:男主|女主|女主角)(?:设定|档案)|s\d+\s*主角[^\s（(]{1,8})(?:\s*[（(][^）)]{1,14}[）)])*[\s】\]\)）]*$|\{\{\s*user\s*\}\}\s*(?:档案|设定|身份|[·|｜])|\[二选一[^\]]*\]\s*\{\{\s*user\s*\}\})/i;

const USER_BODY_TAG_RE =
  /(?:<(?:role_user|sample_user|角色设定--\{\{\s*user\s*\}\})|<character_basic\s+character="(?:<user>|\{\{\s*user\s*\}\}|主角)")/i;

const PROFILE_FIELD_RE =
  /(姓名|性别|年龄|身份|外貌|体型|背景|职业|身高|三围|罩杯|name\s*[:：]|age\s*[:：]|gender\s*[:：]|角色档案|基础信息|你是\{\{\s*user\s*\}\}|扮演主角|家族|血脉|少爷|大小姐|太后|女帝|弟子|公主|皇子|皇帝)/i;

const OPTIONAL_EXAMPLE_RE =
  /(这是示例主角|用自定义主角时以你填报的档案为准|忽略本条目)/;

const DESC_FIXED_PROTAG_RE =
  /(女性主角视角|女主视角|男性主角视角|男主视角|user\s*设定\s*[:：]|玩家设定\s*[:：]|主角设定\s*[:：]|【主角[：:][^\n】]{1,20}】|扮演主角[\u4e00-\u9fa5A-Za-z]{1,8}|你是\{\{\s*user\s*\}\}[，,]\s*\d+岁)/i;

const GENERIC_PLACEHOLDERS = new Set([
  "主角",
  "玩家",
  "女主",
  "男主",
  "女主角",
  "男主角",
  "主人公",
  "男性",
  "女性",
  "未知",
  "待定",
  "自定义",
  "无名",
  "少爷",
  "大小姐",
]);

function extractConcreteProtagonistName(text: string): string | null {
  const patterns = [
    /扮演主角([\u4e00-\u9fa5]{2,4})/,
    /【主角[：:]\s*([\u4e00-\u9fa5]{2,4})\s*】/,
    /^(?:S\d+\s*)?主角\s*([\u4e00-\u9fa5]{2,4})(?:\s*[（(｜|]|$)/m,
    /^([\u4e00-\u9fa5]{2,4})\s*[｜|]\s*主角\s*[｜|]\s*\{\{\s*user\s*\}\}/m,
    /(?:姓名|角色名称|name)\s*[:：]\s*["“”']?([\u4e00-\u9fa5]{2,4})["“”']?(?:\s|$|[｜|，,（(])/i,
    /#\s*主角档案\s+([\u4e00-\u9fa5]{2,4})(?:\s|$)/,
  ];
  for (const re of patterns) {
    const match = text.match(re);
    const candidate = match?.[1]?.trim();
    if (
      candidate &&
      !candidate.includes("{{") &&
      !candidate.includes("<") &&
      !GENERIC_PLACEHOLDERS.has(candidate)
    ) {
      return candidate;
    }
  }
  return null;
}

/**
 * Mirrors Rust `detect_card_native_user_profile` so Theater UI can warn when an
 * existing session still injects an external global persona over a card-native protagonist.
 */
export function detectCardNativeUserProfile(
  card: TheaterCharacterCard | null | undefined,
): CardNativeUserProfile | null {
  if (!card) return null;

  const entries = [...(card.lorebook ?? [])]
    .filter((entry) => entry.enabled !== false)
    .sort((a, b) => Number(Boolean(b.constant)) - Number(Boolean(a.constant)));

  for (const entry of entries) {
    const title = (entry.name ?? "").trim();
    const content = (entry.content ?? "").trim();
    if (!content || OPTIONAL_EXAMPLE_RE.test(content)) continue;
    if (title && RULE_OR_NPC_TITLE_RE.test(title)) continue;
    const titleMatches = Boolean(title && EXPLICIT_USER_TITLE_RE.test(title));
    const bodyTagMatches = Boolean(entry.constant && USER_BODY_TAG_RE.test(content));
    if ((titleMatches && PROFILE_FIELD_RE.test(content)) || bodyTagMatches) {
      return {
        source: title ? `世界书「${title}」` : "卡内世界书",
        detectedName:
          extractConcreteProtagonistName(title) ?? extractConcreteProtagonistName(content),
      };
    }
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

  return null;
}
