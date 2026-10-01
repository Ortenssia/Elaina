export const STARDUST_LANGUAGES = [
  ["zh", "中文"], ["en", "英语"], ["ja", "日语"], ["ko", "韩语"],
  ["fr", "法语"], ["de", "德语"], ["es", "西班牙语"], ["pt", "葡萄牙语"],
  ["it", "意大利语"], ["ru", "俄语"], ["ar", "阿拉伯语"],
] as const;

export function StardustLanguageLabel(language: string): string {
  if (language === "auto") return "自动识别";
  return STARDUST_LANGUAGES.find(([code]) => code === language)?.[1] ?? language;
}
