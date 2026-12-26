import { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { TheaterCharacterCard } from "../../../Service/theaterApi";
import type { CardAccentPalette, TheaterStageSurfaceTheme } from "../../../Sandbox/themeTokens";
import type { ExtractedCardHtmlWidget } from "../TheaterHtmlWidget";
import {
  createNeutralCardAccentPalette,
  extractAccentFromHtmlSync,
  extractCardAccentPalette,
  extractProseColorsFromCardScripts,
  rebalancePaletteForSurface,
} from "../cardAccentExtractor";

export interface UseTheaterCardAccentParams {
  activeCard: TheaterCharacterCard | null;
  effectiveRenderPipeline: "grimoire" | "tavern_compat";
  activeStageTheme: TheaterStageSurfaceTheme;
  isLiveStreamingTurn: boolean;
  isWaitingFirstStreamBeat: boolean;
  inlineWidgets: ExtractedCardHtmlWidget[];
  statusWidgets: ExtractedCardHtmlWidget[];
  activeTurnRawSource: string;
}

export interface UseTheaterCardAccentResult {
  cardAccentPalette: CardAccentPalette;
  isModernTavernSurface: boolean;
  isDarkResolvedSurface: boolean;
}

/**
 * Extracts and caches the active card's adaptive accent palette & dark-mode flag
 * with zero streaming recomputation overhead.
 */
export function useTheaterCardAccent({
  activeCard,
  effectiveRenderPipeline,
  activeStageTheme,
  isLiveStreamingTurn,
  isWaitingFirstStreamBeat,
  inlineWidgets,
  statusWidgets,
  activeTurnRawSource,
}: UseTheaterCardAccentParams): UseTheaterCardAccentResult {
  const isModernTavernSurface =
    effectiveRenderPipeline === "tavern_compat" && activeStageTheme !== "parchment";

  const cardAvatarUrlForAccent = activeCard?.avatarPath
    ? convertFileSrc(activeCard.avatarPath)
    : null;

  // Keep the last settled card accent per card so live token streaming never flickers or recomputes CSS extraction.
  const lastSettledAccentByCardRef = useRef<Record<string, CardAccentPalette>>({});
  const [avatarAccentByCard, setAvatarAccentByCard] = useState<Record<string, CardAccentPalette>>(
    {},
  );

  const cardAccentHtmlSources = useMemo<string[]>(() => {
    if (
      effectiveRenderPipeline !== "tavern_compat" ||
      isLiveStreamingTurn ||
      isWaitingFirstStreamBeat
    ) {
      return [];
    }
    const sources: string[] = [];
    for (const w of inlineWidgets) {
      if (w.html) sources.push(w.html);
    }
    for (const w of statusWidgets) {
      if (w.html) sources.push(w.html);
    }
    if (activeTurnRawSource) {
      sources.push(activeTurnRawSource);
    }
    return sources;
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    inlineWidgets,
    statusWidgets,
    activeTurnRawSource,
  ]);

  const syncHtmlAccent = useMemo<CardAccentPalette | null>(() => {
    if (effectiveRenderPipeline !== "tavern_compat") return null;
    if (isLiveStreamingTurn || isWaitingFirstStreamBeat) {
      return (activeCard?.id ? lastSettledAccentByCardRef.current[activeCard.id] : null) ?? null;
    }
    const cardKey = activeCard?.id ?? "anonymous";
    const extracted = extractAccentFromHtmlSync({
      cardId: cardKey,
      htmlSamples: cardAccentHtmlSources,
    });
    if (extracted && activeCard?.id) {
      lastSettledAccentByCardRef.current[activeCard.id] = extracted;
    }
    return extracted;
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    activeCard?.id,
    cardAccentHtmlSources,
  ]);

  // Async offscreen-canvas fallback on card avatar when HTML CSS has no chromatic accent.
  useEffect(() => {
    if (effectiveRenderPipeline !== "tavern_compat") return;
    if (isLiveStreamingTurn || isWaitingFirstStreamBeat) return;
    const cardId = activeCard?.id;
    if (!cardId) return;
    if (syncHtmlAccent) return;
    if (!cardAvatarUrlForAccent) return;
    let cancelled = false;
    void extractCardAccentPalette({
      cardId,
      htmlSamples: cardAccentHtmlSources,
      avatarUrl: cardAvatarUrlForAccent,
    }).then((palette) => {
      if (cancelled) return;
      lastSettledAccentByCardRef.current[cardId] = palette;
      setAvatarAccentByCard((prev) =>
        prev[cardId]?.accentHex === palette.accentHex &&
        prev[cardId]?.isDarkCard === palette.isDarkCard
          ? prev
          : { ...prev, [cardId]: palette },
      );
    });
    return () => {
      cancelled = true;
    };
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    activeCard?.id,
    syncHtmlAccent,
    cardAvatarUrlForAccent,
    cardAccentHtmlSources,
  ]);

  const scriptProseColors = useMemo(
    () => extractProseColorsFromCardScripts(activeCard?.tavernHelperScripts),
    [activeCard?.tavernHelperScripts],
  );

  const cardAccentPalette = useMemo<CardAccentPalette>(() => {
    const forceDark = activeStageTheme === "nocturne";
    if (effectiveRenderPipeline !== "tavern_compat") {
      return createNeutralCardAccentPalette(forceDark);
    }
    const base =
      syncHtmlAccent ??
      (activeCard?.id ? avatarAccentByCard[activeCard.id] : null) ??
      (activeCard?.id ? lastSettledAccentByCardRef.current[activeCard.id] : null) ??
      createNeutralCardAccentPalette(forceDark);
    const withProse: CardAccentPalette =
      scriptProseColors.dialogueHex || scriptProseColors.actionHex
        ? {
            ...base,
            ...(scriptProseColors.dialogueHex ? { dialogueHex: scriptProseColors.dialogueHex } : {}),
            ...(scriptProseColors.actionHex ? { actionHex: scriptProseColors.actionHex } : {}),
          }
        : base;
    if (activeStageTheme === "nocturne" && !withProse.isDarkCard) {
      return rebalancePaletteForSurface(withProse, true);
    }
    if (activeStageTheme === "vellum" && withProse.isDarkCard) {
      return rebalancePaletteForSurface(withProse, false);
    }
    return withProse;
  }, [
    effectiveRenderPipeline,
    activeStageTheme,
    syncHtmlAccent,
    activeCard?.id,
    avatarAccentByCard,
    scriptProseColors,
  ]);

  const isDarkResolvedSurface =
    activeStageTheme === "nocturne" ||
    (activeStageTheme === "adaptive" && cardAccentPalette.isDarkCard);

  return {
    cardAccentPalette,
    isModernTavernSurface,
    isDarkResolvedSurface,
  };
}
