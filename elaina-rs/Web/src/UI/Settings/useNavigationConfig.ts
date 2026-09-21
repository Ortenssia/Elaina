import { useState, useEffect, useMemo } from "react";
import { isSettingsTab, type SettingsTab } from "../../Service/settingsTypes";
import { DEFAULT_CHAPTERS, ADVANCED_CHAPTER, TAB_DEFINITIONS, type TabDefinition } from "./settingsNavigation";

interface CustomTabDefinition {
  key: SettingsTab;
  customLabel: string;
}

interface CustomChapterDefinition {
  id: string; // Unique identifier for the chapter
  customTitle: string;
  tabs: SettingsTab[];
}

export interface CustomNavigationConfig {
  chapters: CustomChapterDefinition[];
  tabs: Record<string, CustomTabDefinition>;
}

const STORAGE_KEY = "elaina_ui_navigation_config";

export function sanitizeCustomNavigationConfig(value: unknown): CustomNavigationConfig | null {
  if (!value || typeof value !== "object") return null;
  const raw = value as { chapters?: unknown; tabs?: unknown };
  if (!Array.isArray(raw.chapters)) return null;

  const seen = new Set<SettingsTab>();
  const chapters = raw.chapters.flatMap((chapter, index) => {
    if (!chapter || typeof chapter !== "object") return [];
    const item = chapter as { id?: unknown; customTitle?: unknown; tabs?: unknown };
    if (!Array.isArray(item.tabs)) return [];
    const tabs = item.tabs.map((tab) => tab === "providers" ? "models" : tab).filter(isSettingsTab)
      .filter((tab) => { if (seen.has(tab)) return false; seen.add(tab); return true; });
    if (tabs.length === 0) return [];
    return [{
      id: typeof item.id === "string" && item.id.trim() ? item.id : `custom_chapter_${index}`,
      customTitle: typeof item.customTitle === "string" ? item.customTitle : "未命名章节",
      tabs,
    }];
  });
  if (chapters.length === 0) return null;

  const tabs: Record<string, CustomTabDefinition> = {};
  if (raw.tabs && typeof raw.tabs === "object") {
    for (const [key, definition] of Object.entries(raw.tabs as Record<string, unknown>)) {
      if (!isSettingsTab(key) || !definition || typeof definition !== "object") continue;
      const label = (definition as { customLabel?: unknown }).customLabel;
      const retiredLabel = key === "models" && ["思考回路", "魔力源泉", "魔力泉源"].includes(String(label));
      tabs[key] = { key, customLabel: typeof label === "string" && !retiredLabel ? label : TAB_DEFINITIONS[key].label };
    }
  }
  return { chapters, tabs };
}

export function useNavigationConfig(developerMode: boolean) {
  const [customConfig, setCustomConfig] = useState<CustomNavigationConfig | null>(null);

  // Load from local storage on mount
  useEffect(() => {
    try {
      const stored = localStorage.getItem(STORAGE_KEY);
      if (stored) {
        const sanitized = sanitizeCustomNavigationConfig(JSON.parse(stored));
        setCustomConfig(sanitized);
        if (sanitized) localStorage.setItem(STORAGE_KEY, JSON.stringify(sanitized));
        else localStorage.removeItem(STORAGE_KEY);
      }
    } catch (e) {
      console.error("Failed to load navigation config", e);
    }
  }, []);

  // Save to local storage whenever it changes
  const updateCustomConfig = (newConfig: CustomNavigationConfig | null) => {
    newConfig = sanitizeCustomNavigationConfig(newConfig);
    setCustomConfig(newConfig);
    if (newConfig) {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(newConfig));
    } else {
      localStorage.removeItem(STORAGE_KEY);
    }
  };

  // Compute the final visible chapters and tabs
  const computedNavigation = useMemo(() => {
    let baseChapters = [...DEFAULT_CHAPTERS];

    // If we have custom config, overlay it
    if (customConfig && customConfig.chapters && customConfig.chapters.length > 0) {
      baseChapters = customConfig.chapters.map(customChapter => ({
        title: customChapter.customTitle || "未命名章节",
        hint: "", // We can just hide the hint or use the custom title
        tabs: customChapter.tabs,
      }));
    }

    if (developerMode) {
      baseChapters.push(ADVANCED_CHAPTER);
    }

    return {
      chapters: baseChapters,
      getTabDef: (tab: SettingsTab): TabDefinition => {
        const defaultDef = TAB_DEFINITIONS[tab];
        if (!defaultDef) return { key: tab, label: tab, hint: "", sigil: "·", title: tab, subtitle: "", visibility: "default" };
        
        const customDef = customConfig?.tabs ? customConfig.tabs[tab] : undefined;
        if (customDef && customDef.customLabel) {
          return {
            ...defaultDef,
            label: customDef.customLabel,
            title: customDef.customLabel,
          };
        }
        return defaultDef;
      }
    };
  }, [customConfig, developerMode]);

  // Editor helper functions
  const resetToDefault = () => {
    updateCustomConfig(null);
  };

  const getEditableConfig = (): CustomNavigationConfig => {
    if (customConfig) return JSON.parse(JSON.stringify(customConfig));
    
    // Generate from default
    const chapters: CustomChapterDefinition[] = DEFAULT_CHAPTERS.map((ch, idx) => ({
      id: `default_chapter_${idx}`,
      customTitle: ch.title,
      tabs: [...ch.tabs],
    }));

    const tabs: Record<string, CustomTabDefinition> = {};
    for (const key of Object.keys(TAB_DEFINITIONS)) {
      tabs[key] = {
        key: key as SettingsTab,
        customLabel: TAB_DEFINITIONS[key as SettingsTab].label,
      };
    }

    return { chapters, tabs };
  };

  return {
    chapters: computedNavigation.chapters,
    getTabDef: computedNavigation.getTabDef,
    customConfig,
    updateCustomConfig,
    resetToDefault,
    getEditableConfig,
  };
}
