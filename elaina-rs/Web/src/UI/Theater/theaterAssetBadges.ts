import {
  isSPresetOutputActive,
  isSPresetRequestActive,
  type TheaterPreset,
  type TheaterRegexScript,
  type TheaterWorldbook,
} from "../../Service/theaterApi";
import { scriptProducesHtmlSkinWidget } from "./renderers/theaterDisplayRegex";

export type AssetBadgeTone = "crimson" | "indigo" | "amber" | "emerald" | "slate";

export interface TheaterAssetBadge {
  label: string;
  tone: AssetBadgeTone;
  title?: string;
}

export type PresetAssetCategory =
  | "general"
  | "dedicated"
  | "spreset"
  | "scripted"
  | "anti_truncation";

export interface PresetAssetClassification {
  /** Explicit `preset.scopeTag` if set, otherwise an inferred hint for known dedicated presets. */
  effectiveScopeTag: string;
  isExplicitScopeTag: boolean;
  isDedicated: boolean;
  category: PresetAssetCategory;
  hasSpreset: boolean;
  spresetActive: boolean;
  enabledToolCount: number;
  helperScriptCount: number;
  enabledHelperScriptCount: number;
  htmlSkinRegexCount: number;
  promptSofteningRegexCount: number;
  badges: TheaterAssetBadge[];
}

export type WorldbookAssetCategory = "general" | "gvu_plugin" | "model_patch" | "card_bound" | "custom";

export interface WorldbookAssetClassification {
  effectiveScopeTag: string;
  isExplicitScopeTag: boolean;
  isDedicated: boolean;
  category: WorldbookAssetCategory;
  gvuNamespace: string | null;
  linkedGlobalRegexIds: string[];
  linkedGlobalRegexEnabledCount: number;
  badges: TheaterAssetBadge[];
}

export interface GlobalRegexAttribution {
  label: string;
  tone: AssetBadgeTone;
  isGvu: boolean;
  gvuNamespace: string | null;
  linkedWorldbookId: string | null;
  linkedWorldbookName: string | null;
  directionLabel: "双端" | "发包侧" | "显示侧" | "常规";
}

export const PRESET_SCOPE_QUICK_OPTIONS: string[] = [
  "通用",
  "Gemini专用",
  "Gemini/反代专用",
  "反代防截断套件",
  "原生伊蕾娜专用",
  "双语/好感套件",
  "专卡配套",
];

export const WORLDBOOK_SCOPE_QUICK_OPTIONS: string[] = [
  "通用词库",
  "专卡配套",
  "模型专用补丁",
  "GVU系统插件",
  "自定义词条",
];

function extractGvuNamespaceFromText(text: string): string | null {
  const m = text.match(
    /(?:\[G(?:Schema|InitVar)_|Global(?:UpdateVariable|StatusPlaceHolderImpl)_)([A-Za-z0-9_-]+)/i,
  );
  return m?.[1] ? m[1].toLowerCase() : null;
}

function inferPresetScopeTag(preset: TheaterPreset): string {
  const name = preset.name || "";
  if (preset.outputMode === "director_ndjson") return "原生伊蕾娜专用";
  if (preset.builtin) return "通用内置";
  if (/meowssiah|小猫之神/i.test(name)) return "Gemini/反代专用";
  if (/starlight/i.test(name)) return "反代防截断套件";
  if (/trans-am/i.test(name)) return "双语/好感套件";
  if (/ny-gemini|hemini|命定之诗|命定·织梦/i.test(name)) return "Gemini专用";
  const promptSample = (preset.prompts ?? [])
    .slice(0, 12)
    .map((p) => `${p.name} ${p.content.slice(0, 80)}`)
    .join(" ");
  if (/gemini/i.test(promptSample)) return "Gemini专用";
  return "";
}

export function classifyTheaterPreset(preset: TheaterPreset): PresetAssetClassification {
  const explicitScope = (preset.scopeTag ?? "").trim();
  const effectiveScopeTag = explicitScope || inferPresetScopeTag(preset);
  const hasSpreset = Boolean(preset.spreset);
  const spresetActive = isSPresetRequestActive(preset) || isSPresetOutputActive(preset);
  const enabledToolCount = Object.values(preset.spreset?.toolBindings ?? {}).filter(
    (t) => t.enabled,
  ).length;
  const helperScripts = preset.tavernHelperScripts ?? [];
  const helperScriptCount = helperScripts.length;
  const enabledHelperScriptCount = helperScripts.filter((s) => s.enabled).length;
  const regexScripts = preset.regexScripts ?? [];
  const htmlSkinRegexCount = regexScripts.filter((r) => scriptProducesHtmlSkinWidget(r)).length;
  const promptSofteningRegexCount = regexScripts.filter(
    (r) =>
      r.promptOnly &&
      !r.markdownOnly &&
      /防截断|柔化|越狱|过滤|脱敏/i.test(r.name || ""),
  ).length;

  const isNdjson = preset.outputMode === "director_ndjson";
  const isDedicated =
    isNdjson ||
    /专用|配套|防截断|套件|专卡/i.test(effectiveScopeTag) ||
    /gemini|hemini|meowssiah|命定/i.test(preset.name || "");

  let category: PresetAssetCategory = "general";
  if (isNdjson || /专卡|伊蕾娜专用/i.test(effectiveScopeTag)) {
    category = "dedicated";
  } else if (promptSofteningRegexCount >= 5 || /防截断/i.test(effectiveScopeTag)) {
    category = "anti_truncation";
  } else if (helperScriptCount > 0) {
    category = "scripted";
  } else if (hasSpreset) {
    category = "spreset";
  } else if (isDedicated) {
    category = "dedicated";
  }

  const badges: TheaterAssetBadge[] = [];
  if (effectiveScopeTag) {
    badges.push({
      label: effectiveScopeTag,
      tone: isDedicated ? "amber" : "emerald",
      title: explicitScope ? "手动专用标记" : "自动识别适用范围（可在预设编辑器修改）",
    });
  }
  if (isNdjson) {
    badges.push({
      label: "NDJSON导演",
      tone: "crimson",
      title: "结构化多节拍导演协议，普通酒馆长文卡不建议选用",
    });
  }
  if (hasSpreset) {
    badges.push({
      label: spresetActive ? "✦ SPreset" : "SPreset 旁路",
      tone: spresetActive ? "crimson" : "slate",
      title: "含 SPreset 请求/输出 JS 脚本管线",
    });
  }
  if (enabledToolCount > 0) {
    badges.push({
      label: `工具 ${enabledToolCount}`,
      tone: "indigo",
      title: "启用了 SPreset 虚拟工具调用",
    });
  }
  if (helperScriptCount > 0) {
    badges.push({
      label:
        enabledHelperScriptCount > 0
          ? `助手脚本 ${enabledHelperScriptCount}/${helperScriptCount}`
          : `含面板脚本 ${helperScriptCount}`,
      tone: enabledHelperScriptCount > 0 ? "indigo" : "slate",
      title: "包含酒馆助手前端/后处理 JS 脚本",
    });
  }
  if (promptSofteningRegexCount >= 5) {
    badges.push({
      label: `防截断正则 ${promptSofteningRegexCount}`,
      tone: "amber",
      title: "包含大量发包侧柔化/防截断正则规则",
    });
  } else if (htmlSkinRegexCount > 0) {
    badges.push({
      label: `前端正则 ${htmlSkinRegexCount}`,
      tone: "slate",
      title: "包含可渲染 HTML 皮肤卡片的显示正则",
    });
  }

  return {
    effectiveScopeTag,
    isExplicitScopeTag: Boolean(explicitScope),
    isDedicated,
    category,
    hasSpreset,
    spresetActive,
    enabledToolCount,
    helperScriptCount,
    enabledHelperScriptCount,
    htmlSkinRegexCount,
    promptSofteningRegexCount,
    badges,
  };
}

export function classifyTheaterWorldbook(
  wb: TheaterWorldbook,
  globalRegexScripts: TheaterRegexScript[] = [],
): WorldbookAssetClassification {
  const explicitScope = (wb.scopeTag ?? "").trim();
  const entries = wb.entries ?? [];
  const entryHeadText = entries
    .slice(0, 12)
    .map((e) => `${e.name}\n${(e.content || "").slice(0, 160)}`)
    .join("\n");

  const gvuNamespace = extractGvuNamespaceFromText(`${wb.name}\n${entryHeadText}`);
  const isGvu = Boolean(gvuNamespace) || /\bGVU\b|GSchema_|GInitVar_/i.test(entryHeadText);

  const linkedRegexes = isGvu
    ? globalRegexScripts.filter((rx) => {
        const hay = `${rx.id} ${rx.name} ${rx.findRegex} ${rx.replaceString}`;
        if (gvuNamespace && hay.toLowerCase().includes(gvuNamespace)) return true;
        if (/\[GVU\]/i.test(rx.name || "") && /子宫|nsfw/i.test(`${wb.name} ${rx.name}`)) {
          return true;
        }
        return false;
      })
    : [];

  const isModelPatch =
    !isGvu &&
    (/针对\s*4a|针对\s*gemini|禁止问句|模型补丁|补丁/i.test(`${wb.name} ${explicitScope}`) ||
      (entries.length <= 2 && /针对|补丁|禁用|防抢话/i.test(wb.name || "")));

  const isCardBound =
    !isGvu &&
    !isModelPatch &&
    (/专卡|配套/i.test(explicitScope) ||
      /pajk|碧云高级中学|睾阴体液学/i.test(`${wb.name} ${entryHeadText}`));

  let inferredScope = "";
  let category: WorldbookAssetCategory = "general";
  if (isGvu) {
    category = "gvu_plugin";
    inferredScope = "GVU系统插件";
  } else if (isModelPatch) {
    category = "model_patch";
    const modelHint = wb.name.match(/针对\s*([A-Za-z0-9._-]+)/i)?.[1];
    inferredScope = modelHint ? `模型专用补丁 · ${modelHint}` : "模型专用补丁";
  } else if (isCardBound) {
    category = "card_bound";
    inferredScope = /pajk|碧云高级中学/i.test(`${wb.name} ${entryHeadText}`)
      ? "专卡配套 · 碧云高级中学"
      : "专卡配套";
  } else if (entries.length <= 2) {
    category = "custom";
    inferredScope = "自定义词条";
  } else {
    category = "general";
    inferredScope = "通用词库";
  }

  const effectiveScopeTag = explicitScope || inferredScope;
  const isDedicated =
    category === "gvu_plugin" ||
    category === "model_patch" ||
    category === "card_bound" ||
    /专用|专卡|配套|补丁|GVU/i.test(effectiveScopeTag);

  const badges: TheaterAssetBadge[] = [];
  if (effectiveScopeTag) {
    const tone: AssetBadgeTone =
      category === "gvu_plugin"
        ? "crimson"
        : category === "model_patch" || category === "card_bound" || isDedicated
          ? "amber"
          : category === "custom"
            ? "slate"
            : "emerald";
    badges.push({
      label: effectiveScopeTag,
      tone,
      title: explicitScope ? "手动专用标记" : "自动识别世界书类型（可在右侧编辑修改）",
    });
  }
  if (isGvu && linkedRegexes.length > 0) {
    const enCount = linkedRegexes.filter((r) => r.enabled).length;
    badges.push({
      label: `配套正则 ${enCount}/${linkedRegexes.length}`,
      tone: enCount === linkedRegexes.length ? "indigo" : "amber",
      title: `已关联 ${linkedRegexes.length} 条全局 [GVU] 正则，当前启用 ${enCount} 条`,
    });
  }

  return {
    effectiveScopeTag,
    isExplicitScopeTag: Boolean(explicitScope),
    isDedicated,
    category,
    gvuNamespace,
    linkedGlobalRegexIds: linkedRegexes.map((r) => r.id),
    linkedGlobalRegexEnabledCount: linkedRegexes.filter((r) => r.enabled).length,
    badges,
  };
}

export function classifyGlobalRegexScript(
  rx: TheaterRegexScript,
  worldbooks: TheaterWorldbook[] = [],
): GlobalRegexAttribution {
  const hay = `${rx.id} ${rx.name} ${rx.findRegex} ${rx.replaceString}`;
  const gvuNamespace = extractGvuNamespaceFromText(hay);
  const isGvu = Boolean(gvuNamespace) || /\[GVU\]/i.test(rx.name || "");

  let linkedWb: TheaterWorldbook | null = null;
  if (isGvu) {
    for (const wb of worldbooks) {
      const cls = classifyTheaterWorldbook(wb, []);
      if (
        (gvuNamespace && cls.gvuNamespace === gvuNamespace) ||
        (cls.category === "gvu_plugin" && /子宫|nsfw/i.test(`${wb.name} ${rx.name}`))
      ) {
        linkedWb = wb;
        break;
      }
    }
  }

  const directionLabel: GlobalRegexAttribution["directionLabel"] =
    rx.markdownOnly && rx.promptOnly
      ? "双端"
      : rx.promptOnly
        ? "发包侧"
        : rx.markdownOnly
          ? "显示侧"
          : "常规";

  if (linkedWb) {
    return {
      label: `GVU配套 · ${linkedWb.name}`,
      tone: "crimson",
      isGvu: true,
      gvuNamespace,
      linkedWorldbookId: linkedWb.id,
      linkedWorldbookName: linkedWb.name,
      directionLabel,
    };
  }
  if (isGvu) {
    return {
      label: gvuNamespace ? `GVU插件 · ${gvuNamespace}` : "GVU系统正则",
      tone: "crimson",
      isGvu: true,
      gvuNamespace,
      linkedWorldbookId: null,
      linkedWorldbookName: null,
      directionLabel,
    };
  }
  return {
    label: "全局通用正则",
    tone: "slate",
    isGvu: false,
    gvuNamespace: null,
    linkedWorldbookId: null,
    linkedWorldbookName: null,
    directionLabel,
  };
}

export function assetBadgeToneClass(tone: AssetBadgeTone): string {
  switch (tone) {
    case "crimson":
      return "border-[#9E3B49]/40 bg-[#F8E9E4] text-[#862D3A]";
    case "indigo":
      return "border-[#38487E]/30 bg-[#EEF1FA] text-[#334A78]";
    case "amber":
      return "border-[#C58C38]/45 bg-[#FBF1DC] text-[#845318]";
    case "emerald":
      return "border-[#2E6B4E]/32 bg-[#EAF5EE] text-[#245940]";
    default:
      return "border-[#C5A265]/35 bg-[#F4EAD8]/70 text-[#7A6347]";
  }
}
