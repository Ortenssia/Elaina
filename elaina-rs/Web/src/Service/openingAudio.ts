import { commandBus } from "./commandBus";
import { getRandomOpening, type Opening } from "./openingGenerator";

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

export async function selectCachedOpening(_language: string): Promise<Opening> {
  return getRandomOpening();
}

/** Background opening reserve pre-synthesis is disabled; openings synthesize live. */
export async function prepareOpeningReserve(
  _language: string,
  _selected: Opening,
  _cancelled: () => boolean,
) {
  return;
}
