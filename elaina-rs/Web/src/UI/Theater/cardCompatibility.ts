import type { TheaterCharacterCard } from "../../Service/theaterApi";
import {
  classifyCardOpenings,
  pickRecommendedDefaultGreetingIndex,
  type ClassifiedOpeningGreeting,
} from "./openingGreetings";
import { scriptProducesHtmlSkinWidget } from "./renderers/tavernCompatPipeline";

export type CardCompatibilityTier =
  | "native"
  | "frontend_ready"
  | "host_script_limited"
  | "empty_opening";

export interface CardCompatibilityReport {
  tier: CardCompatibilityTier;
  badgeLabel: string;
  summary: string;
  warnings: string[];
  openings: ClassifiedOpeningGreeting[];
  recommendedGreetingIndex: number;
  recommendedRenderMode: "grimoire" | "tavern_compat";
  narrativeCount: number;
  interactiveCount: number;
  placeholderCount: number;
  htmlWidgetScriptCount: number;
}

/**
 * Pure import-time and catalog-time static compatibility linter for SillyTavern character cards.
 * Classifies cards into clear compatibility tiers so users know immediately whether a card is
 * pure narrative (`原生直玩`), regex-frontend (`前端兼容`), or relies on host-DOM scripts
 * (`宿主脚本受限`) — with zero runtime overhead or side effects.
 */
export function analyzeCardCompatibility(
  card: TheaterCharacterCard | null | undefined,
): CardCompatibilityReport {
  if (!card) {
    return {
      tier: "empty_opening",
      badgeLabel: "空卡",
      summary: "未读取到有效角色卡数据",
      warnings: [],
      openings: [],
      recommendedGreetingIndex: 0,
      recommendedRenderMode: "grimoire",
      narrativeCount: 0,
      interactiveCount: 0,
      placeholderCount: 0,
      htmlWidgetScriptCount: 0,
    };
  }

  if (card.isSummary) {
    const hasFrontend = Boolean(card.hasTavernFrontend);
    const totalOpenings = 1 + (card.alternateGreetingCount ?? 0);
    return {
      tier: hasFrontend ? "frontend_ready" : "native",
      badgeLabel: hasFrontend ? "前端兼容" : "原生直玩",
      summary: hasFrontend
        ? "含卡内界面组件或前端脚本，支持酒馆原版与书卷视图（展开或进入篇章后自动加载完整数据）"
        : totalOpenings > 1
          ? `纯正文角色卡，共 ${totalOpenings} 条开场白，书卷视图体验最佳`
          : "纯正文角色卡，零前端依赖，书卷视图体验最佳",
      warnings: [],
      openings: [],
      recommendedGreetingIndex: 0,
      recommendedRenderMode: hasFrontend ? "tavern_compat" : "grimoire",
      narrativeCount: totalOpenings,
      interactiveCount: 0,
      placeholderCount: 0,
      htmlWidgetScriptCount: hasFrontend ? Math.max(1, card.regexCount ?? 0) : 0,
    };
  }

  const openings = classifyCardOpenings(card);
  const recommendedGreetingIndex = pickRecommendedDefaultGreetingIndex(openings);
  let narrativeCount = 0;
  let interactiveCount = 0;
  let placeholderCount = 0;
  for (const o of openings) {
    if (o.kind === "narrative" || o.kind === "prompt_seed") narrativeCount += 1;
    else if (o.kind === "interactive_launcher") interactiveCount += 1;
    else placeholderCount += 1;
  }

  const htmlWidgetScriptCount = (card.regexScripts ?? []).filter((s) =>
    scriptProducesHtmlSkinWidget(s),
  ).length;
  const warnings: string[] = [];

  if (openings.length === 0) {
    return {
      tier: "empty_opening",
      badgeLabel: "无开场白",
      summary: "该卡未设置开场白，开启后可直接输入行动自由起手",
      warnings: ["角色卡未包含预设开场白（first_mes 为空）"],
      openings,
      recommendedGreetingIndex: 0,
      recommendedRenderMode: htmlWidgetScriptCount > 0 ? "tavern_compat" : "grimoire",
      narrativeCount,
      interactiveCount,
      placeholderCount,
      htmlWidgetScriptCount,
    };
  }

  const firstOpening = openings[0];
  if (firstOpening.kind === "unsupported_placeholder") {
    if (narrativeCount > 0 || interactiveCount > 0) {
      warnings.push(
        `首条开场白为酒馆宿主脚本占位符（${firstOpening.rawSnippet || "空"}），新开篇章将自动跳过并从 #${recommendedGreetingIndex + 1} 开局`,
      );
    } else {
      warnings.push(
        `首条开场白（${firstOpening.rawSnippet || "空"}）依赖 SillyTavern 宿主脚本注入，无独立正文，可直接输入开场指令游玩`,
      );
    }
  } else if (placeholderCount > 0) {
    warnings.push(`包含 ${placeholderCount} 条占位符开场白，已在挑选器中单独标出`);
  }

  let tier: CardCompatibilityTier;
  let badgeLabel: string;
  let summary: string;

  if (firstOpening.kind === "unsupported_placeholder") {
    tier = "host_script_limited";
    badgeLabel = narrativeCount > 0 ? "正文可玩·跳过占位" : "宿主脚本受限";
    summary =
      narrativeCount > 0
        ? `首条为宿主占位符，已自动跳过；其余 ${narrativeCount} 条正文开局可直接游玩`
        : "开场页依赖酒馆宿主脚本，无备用正文开场白（可手输开局直接玩）";
  } else if (htmlWidgetScriptCount > 0 || interactiveCount > 0) {
    tier = "frontend_ready";
    badgeLabel = "前端兼容";
    summary =
      interactiveCount > 0
        ? `含 ${interactiveCount} 条交互入口${narrativeCount > 0 ? ` + ${narrativeCount} 条正文开局` : ""}，已在沙盒兼容运行`
        : `含 ${htmlWidgetScriptCount} 项卡内界面组件（状态栏/美化），支持酒馆原版与书卷视图`;
  } else {
    tier = "native";
    badgeLabel = "原生直玩";
    summary =
      openings.length > 1
        ? `纯正文角色卡，共 ${openings.length} 条开场白，书卷视图体验最佳`
        : "纯正文角色卡，零前端依赖，书卷视图体验最佳";
  }

  const recommendedRenderMode: "grimoire" | "tavern_compat" =
    htmlWidgetScriptCount > 0 || interactiveCount > 0 ? "tavern_compat" : "grimoire";

  return {
    tier,
    badgeLabel,
    summary,
    warnings,
    openings,
    recommendedGreetingIndex,
    recommendedRenderMode,
    narrativeCount,
    interactiveCount,
    placeholderCount,
    htmlWidgetScriptCount,
  };
}
