import { useState, useEffect, useMemo } from "react";
import type { SettingsTab } from "../../Service/settingsTypes";
import { DEFAULT_CHAPTERS, ADVANCED_CHAPTER, TAB_DEFINITIONS, type TabDefinition } from "./settingsNavigation";

export interface CustomTabDefinition {
  key: SettingsTab;
  customLabel: string;
}

export interface CustomChapterDefinition {
  id: string; // Unique identifier for the chapter
  customTitle: string;
  tabs: SettingsTab[];
}

export interface CustomNavigationConfig {
  chapters: CustomChapterDefinition[];
  tabs: Record<string, CustomTabDefinition>;
}

const STORAGE_KEY = "elaina_ui_navigation_config";

export function useNavigationConfig(developerMode: boolean) {
  const [customConfig, setCustomConfig] = useState<CustomNavigationConfig | null>(null);

  // Load from local storage on mount
  useEffect(() => {
    try {
      const stored = localStorage.getItem(STORAGE_KEY);
      if (stored) {
        setCustomConfig(JSON.parse(stored));
      }
    } catch (e) {
      console.error("Failed to load navigation config", e);
    }
  }, []);

  // Save to local storage whenever it changes
  const updateCustomConfig = (newConfig: CustomNavigationConfig | null) => {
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
