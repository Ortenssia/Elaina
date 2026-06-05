import { isGptSovitsProvider, isJapaneseOnlyTtsProvider, normalizeTtsSpeechModeForProvider } from "./tts";

export const renderInteractionText = (mode: string, zh: string, ja: string) => {
  if (mode === "ja") return ja || zh;
  if (mode === "bilingual") {
    if (zh && ja) return `${zh}\n\n${ja}`;
    return zh || ja;
  }
  return zh;
};

export const currentSpeechText = (mode: string, zh: string, ja: string, provider?: string) => {
  const zhCandidate = normalizeSpeakableText(zh);
  const jaCandidate = normalizeSpeakableText(ja);
  if (isJapaneseOnlyTtsProvider(provider)) return jaCandidate;
  const speechMode = normalizeTtsSpeechModeForProvider(provider, mode);
  if (speechMode === "ja_only") {
    if (isGptSovitsProvider(provider)) return jaCandidate;
    return jaCandidate || zhCandidate;
  }
  if (speechMode === "zh_only") return zhCandidate;
  if (speechMode === "bilingual") {
    if (zhCandidate && jaCandidate) return `${zhCandidate}\n\n${jaCandidate}`;
    return zhCandidate || jaCandidate;
  }
  return jaCandidate || zhCandidate;
};

export const normalizeSpeakableText = (text: string) => {
  const trimmed = text.trim();
  const meaningful = trimmed.replace(/[\s\p{P}\p{S}。、，！？…「」『』（）【】《》·~～]+/gu, "");
  if (meaningful.length < 2) return "";
  return trimmed;
};

export const bubbleDurationForText = (text: string) => {
  const normalizedLength = text.replace(/\s+/g, "").length;
  return Math.max(7000, Math.min(18000, 3500 + normalizedLength * 120));
};
