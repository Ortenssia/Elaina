import {
  isJapaneseOnlyTtsProvider,
  normalizeEmotionDecorationStyle,
  type EmotionDecorationStyle,
} from "./tts";
import { selectPrimaryDisplayText } from "./dialogueDisplayLanguage";

export const renderInteractionText = (
  _mode: string,
  zh: string,
  ja: string,
  en: string = "",
  primaryLang: string = "zh",
  subtitleEnabled: boolean = true,
  subtitleLang: string = "ja",
  emotionDecorationStyle: EmotionDecorationStyle | string = "natural",
): { text: string; subtitle?: string } => {
  let primaryText = selectPrimaryDisplayText(primaryLang, zh, ja, en);
  let subtitleText = subtitleLang === "ja" ? ja : subtitleLang === "en" ? en : zh;

  if (subtitleLang === primaryLang) subtitleText = "";
  if (!subtitleEnabled) subtitleText = "";
  if (primaryText === subtitleText) subtitleText = "";

  if (normalizeEmotionDecorationStyle(emotionDecorationStyle) === "restrained") {
    primaryText = stripEmotion(primaryText);
    subtitleText = subtitleText ? stripEmotion(subtitleText) : "";
  }

  return { text: primaryText, subtitle: subtitleText };
};

const stripEmotion = (text: string) => {
  return text
    .replace(/~|～/g, "")
    .replace(/\*.*?\*/g, "") // remove asterisks actions
    .replace(/\(.*?\)/g, "") // remove parenthesis actions
    .replace(/（.*?）/g, "")
    .replace(/[^\p{L}\p{N}\p{P}\p{Z}\r\n]/gu, "") // strip emojis
    .trim();
};

export const currentSpeechText = (language: string, zh: string, ja: string, en: string = "", provider?: string) => {
  const zhCandidate = normalizeSpeakableText(zh);
  const jaCandidate = normalizeSpeakableText(ja);
  const enCandidate = normalizeSpeakableText(en);
  if (isJapaneseOnlyTtsProvider(provider)) return jaCandidate;
  if (language === "zh") return zhCandidate || jaCandidate;
  if (language === "en") return enCandidate || jaCandidate || zhCandidate;
  // Default: "ja" or any unrecognized value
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
  return Math.max(5000, Math.min(12000, 3000 + normalizedLength * 95));
};

export const postSpeechBubbleDurationForText = (text: string) => {
  const normalizedLength = text.replace(/\s+/g, "").length;
  return Math.max(3500, Math.min(6000, 2500 + normalizedLength * 45));
};
