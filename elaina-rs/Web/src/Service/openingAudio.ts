import { commandBus } from "./commandBus";
import { getOpeningPool, getRandomOpening, type Opening } from "./openingGenerator";

export const openingVoiceText = (opening: Opening, language: string) =>
  language === "zh" ? opening.zh : language === "en" ? opening.en : opening.ja;

export async function lookupOpeningAudio(openings: Opening[], language: string) {
  let timer: number | undefined;
  const result = await Promise.race([
    commandBus.lookupCachedSpeech(openings.map(opening => ({
      text: openingVoiceText(opening, language), mood: opening.mood,
    })), language),
    new Promise<never>((_, reject) => {
      timer = window.setTimeout(() => reject(new Error("Opening cache lookup timed out")), 1000);
    }),
  ]).finally(() => window.clearTimeout(timer));
  return result.cached.filter(item => Number.isInteger(item.index)
    && item.index >= 0 && item.index < openings.length && typeof item.wav_path === "string" && item.wav_path.length > 0);
}

export async function selectCachedOpening(language: string): Promise<Opening> {
  const pool = getOpeningPool();
  const cached = await lookupOpeningAudio(pool, language);
  return cached.length ? pool[cached[Math.floor(Math.random() * cached.length)].index] : getRandomOpening();
}

/** Sequential, silent reserve; no speech events or foreground playback. */
export async function prepareOpeningReserve(language: string, selected: Opening, cancelled: () => boolean) {
  const reserve = [selected, ...getOpeningPool().filter(opening => opening.source === "static")]
    .filter((opening, index, all) => all.findIndex(item =>
      openingVoiceText(item, language) === openingVoiceText(opening, language) && item.mood === opening.mood) === index)
    .slice(0, 3);
  for (const opening of reserve) {
    if (cancelled()) return;
    await commandBus.prepareCachedSpeech(openingVoiceText(opening, language), opening.mood, language);
  }
}
